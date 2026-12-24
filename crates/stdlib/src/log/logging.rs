//! `logging` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `logging:getLevelNamesMapping`
fn get_level_names_mapping(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("logging:_nameToLevel").await?,
                "copy",
                Args::default(),
            )
            .await
    })
}

/// `logging:getLevelName`
fn get_level_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let mut result = world
            .call(
                &world.look_up("logging:_levelToName").await?,
                "get",
                Args::new([level.clone()]),
            )
            .await?;
        if !result.is_none() {
            return Ok(result.clone());
        }
        result = world
            .call(
                &world.look_up("logging:_nameToLevel").await?,
                "get",
                Args::new([level.clone()]),
            )
            .await?;
        if !result.is_none() {
            return Ok(result.clone());
        }
        op(world, Op::Mod, &text("Level %s"), &level).await
    })
}

/// `logging:addLevelName`
fn add_level_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let levelname = locals.take("levelName");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = levelname.clone();
            put_item(
                world,
                &world.look_up("logging:_levelToName").await?,
                &level,
                new_3,
            )
            .await?;
            let new_4 = level.clone();
            put_item(
                world,
                &world.look_up("logging:_nameToLevel").await?,
                &levelname,
                new_4,
            )
            .await?;
            Ok(Flow::Next)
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

/// `logging:<lambda>:167`
fn lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(world, "sys:_getframe", Args::new([Val::Int(1)])).await?)
    })
}

/// `logging:currentframe`
fn currentframe(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            return Err(raised(world, &world.name("builtins:Exception")?).await);
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world.get(&exc, "__traceback__.tb_frame.f_back").await?,
                    ));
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

/// `logging:_is_internal_frame`
fn is_internal_frame(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frame = locals.take("frame");
        let filename = call(
            world,
            "posixpath:normcase",
            Args::new([world.get(&frame, "f_code.co_filename").await?]),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(
                equal(world, &filename, &world.look_up("logging:_srcfile").await?).await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(
                    (contains(world, &filename, &text("importlib")).await?)
                        && (contains(world, &filename, &text("_bootstrap")).await?),
                )
            }
        })
    })
}

/// `logging:_checkLevel`
fn check_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let mut rv = Val::None;
        if world
            .is_instance(&level, &world.name("builtins:int")?)
            .await?
        {
            rv = level.clone();
        } else if equal(
            world,
            &call(world, "builtins:str", Args::new([level.clone()])).await?,
            &level,
        )
        .await?
        {
            if !contains(world, &world.look_up("logging:_nameToLevel").await?, &level).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([op(world, Op::Mod, &text("Unknown level: %r"), &level).await?]),
                    )
                    .await?,
                )
                .await);
            }
            rv = item(world, &world.look_up("logging:_nameToLevel").await?, &level).await?;
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("Level not an integer or a valid string: %r"),
                        &Val::tuple([level.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(rv.clone())
    })
}

/// `logging:_prepareFork`
fn prepare_fork(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            world
                .call(
                    &world.look_up("logging:_lock").await?,
                    "acquire",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("logging:_lock").await?,
                            "release",
                            Args::default(),
                        )
                        .await?;
                    return Err(error_2.clone());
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

/// `logging:_afterFork`
fn after_fork(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world.look_up("logging:_lock").await?,
                "release",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:_register_at_fork_reinit_lock`
fn register_at_fork_reinit_lock(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `logging:_register_at_fork_reinit_lock`
fn register_at_fork_reinit_lock_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let instance = locals.take("instance");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("logging:_at_fork_reinit_lock_weakset")
                        .await?,
                    "add",
                    Args::new([instance.clone()]),
                )
                .await?;
            Ok(Flow::Next)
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

/// `logging:_after_at_fork_child_reinit_locks`
fn after_at_fork_child_reinit_locks(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("logging:_at_fork_reinit_lock_weakset")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let handler = thing_2;
            world
                .call(&handler, "_at_fork_reinit", Args::default())
                .await?;
        }
        world
            .call(
                &world.look_up("logging:_lock").await?,
                "_at_fork_reinit",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LogRecord.__init__`
fn log_record_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let level = locals.take("level");
        let pathname = locals.take("pathname");
        let lineno = locals.take("lineno");
        let msg = locals.take("msg");
        let mut args_ = locals.take("args");
        let exc_info = locals.take("exc_info");
        let func = locals.take("func");
        let sinfo = locals.take("sinfo");
        let ct = call(world, "time:time_ns", Args::default()).await?;
        world.set(&this, "name", name.clone()).await?;
        world.set(&this, "msg", msg.clone()).await?;
        if world.is_true(&args_).await?
            && (equal(
                world,
                &call(world, "builtins:len", Args::new([args_.clone()])).await?,
                &Val::Int(1),
            )
            .await?)
            && world
                .is_instance(
                    &item(world, &args_, &Val::Int(0)).await?,
                    &world.look_up("collections.abc:Mapping").await?,
                )
                .await?
            && world
                .is_true(&item(world, &args_, &Val::Int(0)).await?)
                .await?
        {
            args_ = item(world, &args_, &Val::Int(0)).await?;
        }
        world.set(&this, "args", args_.clone()).await?;
        world
            .set(
                &this,
                "levelname",
                call(world, "logging:getLevelName", Args::new([level.clone()])).await?,
            )
            .await?;
        world.set(&this, "levelno", level.clone()).await?;
        world.set(&this, "pathname", pathname.clone()).await?;
        let mut done_1 = block(async {
            world
                .set(
                    &this,
                    "filename",
                    call(world, "posixpath:basename", Args::new([pathname.clone()])).await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "module",
                    item(
                        world,
                        &call(
                            world,
                            "posixpath:splitext",
                            Args::new([world.get(&this, "filename").await?]),
                        )
                        .await?,
                        &Val::Int(0),
                    )
                    .await?,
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    world.set(&this, "filename", pathname.clone()).await?;
                    world.set(&this, "module", text("Unknown module")).await?;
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
        world.set(&this, "exc_info", exc_info.clone()).await?;
        world.set(&this, "exc_text", Val::None).await?;
        world.set(&this, "stack_info", sinfo.clone()).await?;
        world.set(&this, "lineno", lineno.clone()).await?;
        world.set(&this, "funcName", func.clone()).await?;
        world
            .set(
                &this,
                "created",
                op(world, Op::Div, &ct, &Val::Float(1000000000.0)).await?,
            )
            .await?;
        world
            .set(
                &this,
                "msecs",
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Floor,
                        &op(world, Op::Mod, &ct, &Val::Int(1_000_000_000)).await?,
                        &Val::Int(1_000_000),
                    )
                    .await?,
                    &Val::Float(0.0),
                )
                .await?,
            )
            .await?;
        if (equal(world, &world.get(&this, "msecs").await?, &Val::Float(999.0)).await?)
            && (!equal(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([world.get(&this, "created").await?]),
                )
                .await?,
                &op(world, Op::Floor, &ct, &Val::Int(1_000_000_000)).await?,
            )
            .await?)
        {
            world.set(&this, "msecs", Val::Float(0.0)).await?;
        }
        world
            .set(
                &this,
                "relativeCreated",
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Sub,
                        &ct,
                        &world.look_up("logging:_startTime").await?,
                    )
                    .await?,
                    &Val::Float(1000000.0),
                )
                .await?,
            )
            .await?;
        if world
            .is_true(&world.look_up("logging:logThreads").await?)
            .await?
        {
            world
                .set(
                    &this,
                    "thread",
                    call(world, "threading:get_ident", Args::default()).await?,
                )
                .await?;
            world
                .set(
                    &this,
                    "threadName",
                    world
                        .get(
                            &call(world, "threading:current_thread", Args::default()).await?,
                            "name",
                        )
                        .await?,
                )
                .await?;
        } else {
            world.set(&this, "thread", Val::None).await?;
            world.set(&this, "threadName", Val::None).await?;
        }
        if !(world
            .is_true(&world.look_up("logging:logMultiprocessing").await?)
            .await?)
        {
            world.set(&this, "processName", Val::None).await?;
        } else {
            world.set(&this, "processName", text("MainProcess")).await?;
            let mp = call(
                world,
                "sys:modules.get",
                Args::new([text("multiprocessing")]),
            )
            .await?;
            if !mp.is_none() {
                let mut done_3 = block(async {
                    world
                        .set(
                            &this,
                            "processName",
                            world
                                .get(
                                    &world.call(&mp, "current_process", Args::default()).await?,
                                    "name",
                                )
                                .await?,
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                        done_3 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_3? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        if world
            .is_true(&world.look_up("logging:logProcesses").await?)
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([world.look_up("os").await?, text("getpid")]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .set(
                    &this,
                    "process",
                    call(world, "os:getpid", Args::default()).await?,
                )
                .await?;
        } else {
            world.set(&this, "process", Val::None).await?;
        }
        world.set(&this, "taskName", Val::None).await?;
        if world
            .is_true(&world.look_up("logging:logAsyncioTasks").await?)
            .await?
        {
            let asyncio = call(world, "sys:modules.get", Args::new([text("asyncio")])).await?;
            if world.is_true(&asyncio).await? {
                let mut done_5 = block(async {
                    world
                        .set(
                            &this,
                            "taskName",
                            world
                                .call(
                                    &world
                                        .call(&asyncio, "current_task", Args::default())
                                        .await?,
                                    "get_name",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break | Flow::Continue => {}
                }
            }
        }
        Ok(Val::None)
    })
}

/// `logging:LogRecord.__repr__`
fn log_record_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        op(
            world,
            Op::Mod,
            &text("<LogRecord: %s, %s, %s, %s, \"%s\">"),
            &Val::tuple([
                world.get(&this, "name").await?,
                world.get(&this, "levelno").await?,
                world.get(&this, "pathname").await?,
                world.get(&this, "lineno").await?,
                world.get(&this, "msg").await?,
            ]),
        )
        .await
    })
}

/// `logging:LogRecord.getMessage`
fn log_record_get_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut msg = call(
            world,
            "builtins:str",
            Args::new([world.get(&this, "msg").await?]),
        )
        .await?;
        if world.is_true(&world.get(&this, "args").await?).await? {
            msg = op(world, Op::Mod, &msg, &world.get(&this, "args").await?).await?;
        }
        Ok(msg.clone())
    })
}

/// `logging:setLogRecordFactory`
fn set_log_record_factory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let factory = locals.take("factory");
        put_global(world, "logging", "_logRecordFactory", factory.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:getLogRecordFactory`
fn get_log_record_factory(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world.look_up("logging:_logRecordFactory").await
    })
}

/// `logging:makeLogRecord`
fn make_log_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dict = locals.take("dict");
        let rv = call(
            world,
            "logging:_logRecordFactory",
            Args::new([
                Val::None,
                Val::None,
                text(""),
                Val::Int(0),
                text(""),
                Val::tuple([]),
                Val::None,
                Val::None,
            ]),
        )
        .await?;
        world
            .call(
                &world.get(&rv, "__dict__").await?,
                "update",
                Args::new([dict.clone()]),
            )
            .await?;
        Ok(rv.clone())
    })
}

/// `logging:PercentStyle.__init__`
fn percent_style_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fmt = locals.take("fmt");
        let defaults = locals.take("defaults");
        world
            .set(&this, "_fmt", {
                let first_1 = fmt.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world.get(&this, "default_format").await?
                }
            })
            .await?;
        world.set(&this, "_defaults", defaults.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:PercentStyle.usesTime`
fn percent_style_uses_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .call(
                        &world.get(&this, "_fmt").await?,
                        "find",
                        Args::new([world.get(&this, "asctime_search").await?]),
                    )
                    .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `logging:PercentStyle.validate`
fn percent_style_validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "validation_pattern").await?,
                        "search",
                        Args::new([world.get(&this, "_fmt").await?]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("Invalid format '%s' for '%s' style"),
                        &Val::tuple([
                            world.get(&this, "_fmt").await?,
                            item(
                                world,
                                &world.get(&this, "default_format").await?,
                                &Val::Int(0),
                            )
                            .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `logging:PercentStyle._format`
fn percent_style_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut defaults = Val::None;
        let mut values = Val::None;
        if world
            .is_true(&{
                defaults = world.get(&this, "_defaults").await?;
                defaults.clone()
            })
            .await?
        {
            values = op(
                world,
                Op::Or,
                &defaults,
                &world.get(&record, "__dict__").await?,
            )
            .await?;
        } else {
            values = world.get(&record, "__dict__").await?;
        }
        op(world, Op::Mod, &world.get(&this, "_fmt").await?, &values).await
    })
}

/// `logging:PercentStyle.format`
fn percent_style_format_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&this, "_format", Args::new([record.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([op(
                                world,
                                Op::Mod,
                                &text("Formatting field not found in record: %s"),
                                &e,
                            )
                            .await?]),
                        )
                        .await?,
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
        Ok(Val::None)
    })
}

/// `logging:StrFormatStyle._format`
fn str_format_style_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut defaults = Val::None;
        let mut values = Val::None;
        if world
            .is_true(&{
                defaults = world.get(&this, "_defaults").await?;
                defaults.clone()
            })
            .await?
        {
            values = op(
                world,
                Op::Or,
                &defaults,
                &world.get(&record, "__dict__").await?,
            )
            .await?;
        } else {
            values = world.get(&record, "__dict__").await?;
        }
        world
            .call(
                &world.get(&this, "_fmt").await?,
                "format",
                Args::default().all_named(&values, world).await?,
            )
            .await
    })
}

/// `logging:StrFormatStyle.validate`
fn str_format_style_validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fields = call(world, "builtins:set", Args::default()).await?;
        let mut done_1 = block(async {
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.look_up("logging:_str_formatter").await?,
                        "parse",
                        Args::new([world.get(&this, "_fmt").await?]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5, part_6, part_7] = unpack(world, &thing_3).await?;
                let _unused = part_4;
                let fieldname = part_5;
                let spec = part_6;
                let conversion = part_7;
                if world.is_true(&fieldname).await? {
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&this, "field_spec").await?,
                                    "match",
                                    Args::new([fieldname.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "builtins:ValueError",
                                Args::new([op(
                                    world,
                                    Op::Mod,
                                    &text("invalid field name/expression: %r"),
                                    &fieldname,
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await);
                    }
                    world
                        .call(&fields, "add", Args::new([fieldname.clone()]))
                        .await?;
                }
                if world.is_true(&conversion).await?
                    && (!contains(world, &text("rsa"), &conversion).await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([op(
                                world,
                                Op::Mod,
                                &text("invalid conversion: %r"),
                                &conversion,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await);
                }
                if world.is_true(&spec).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&this, "fmt_spec").await?,
                                    "match",
                                    Args::new([spec.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([
                                op(world, Op::Mod, &text("bad specifier: %r"), &spec).await?
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
                let e = Val::from(error_8.clone());
                done_1 = block(async {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([op(world, Op::Mod, &text("invalid format: %s"), &e).await?]),
                        )
                        .await?,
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
        if !world.is_true(&fields).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid format: no fields")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `logging:StringTemplateStyle.__init__`
fn string_template_style_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("logging:StringTemplateStyle"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_tpl",
                call(
                    world,
                    "logging:Template",
                    Args::new([world.get(&this, "_fmt").await?]),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:StringTemplateStyle.usesTime`
fn string_template_style_uses_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fmt = world.get(&this, "_fmt").await?;
        Ok(Val::Bool(
            (ordered(
                world,
                &world
                    .call(&fmt, "find", Args::new([text("$asctime")]))
                    .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_ge,
            )
            .await?)
                || (ordered(
                    world,
                    &world
                        .call(
                            &fmt,
                            "find",
                            Args::new([world.get(&this, "asctime_search").await?]),
                        )
                        .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_ge,
                )
                .await?),
        ))
    })
}

/// `logging:StringTemplateStyle.validate`
fn string_template_style_validate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let pattern = world
            .get(&world.look_up("logging:Template").await?, "pattern")
            .await?;
        let fields = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &pattern,
                    "finditer",
                    Args::new([world.get(&this, "_fmt").await?]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let m = thing_2;
            let d = world.call(&m, "groupdict", Args::default()).await?;
            if world
                .is_true(&item(world, &d, &text("named")).await?)
                .await?
            {
                world
                    .call(
                        &fields,
                        "add",
                        Args::new([item(world, &d, &text("named")).await?]),
                    )
                    .await?;
            } else if world
                .is_true(&item(world, &d, &text("braced")).await?)
                .await?
            {
                world
                    .call(
                        &fields,
                        "add",
                        Args::new([item(world, &d, &text("braced")).await?]),
                    )
                    .await?;
            } else if equal(
                world,
                &world.call(&m, "group", Args::new([Val::Int(0)])).await?,
                &text("$"),
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("invalid format: bare '$' not allowed")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !world.is_true(&fields).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("invalid format: no fields")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `logging:StringTemplateStyle._format`
fn string_template_style_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut defaults = Val::None;
        let mut values = Val::None;
        if world
            .is_true(&{
                defaults = world.get(&this, "_defaults").await?;
                defaults.clone()
            })
            .await?
        {
            values = op(
                world,
                Op::Or,
                &defaults,
                &world.get(&record, "__dict__").await?,
            )
            .await?;
        } else {
            values = world.get(&record, "__dict__").await?;
        }
        world
            .call(
                &world.get(&this, "_tpl").await?,
                "substitute",
                Args::default().all_named(&values, world).await?,
            )
            .await
    })
}

/// `logging:Formatter.__init__`
fn formatter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fmt = locals.take("fmt");
        let datefmt = locals.take("datefmt");
        let style = locals.take("style");
        let validate = locals.take("validate");
        let defaults = locals.take("defaults");
        if !contains(world, &world.look_up("logging:_STYLES").await?, &style).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("Style must be one of: %s"),
                        &world
                            .call(
                                &text(","),
                                "join",
                                Args::new([world
                                    .call(
                                        &world.look_up("logging:_STYLES").await?,
                                        "keys",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?]),
                )
                .await?,
            )
            .await);
        }
        world
            .set(
                &this,
                "_style",
                world
                    .call(
                        &item(
                            world,
                            &item(world, &world.look_up("logging:_STYLES").await?, &style).await?,
                            &Val::Int(0),
                        )
                        .await?,
                        "__call__",
                        Args::new([fmt.clone()]).with("defaults", defaults.clone()),
                    )
                    .await?,
            )
            .await?;
        if world.is_true(&validate).await? {
            world
                .call(
                    &world.get(&this, "_style").await?,
                    "validate",
                    Args::default(),
                )
                .await?;
        }
        world
            .set(&this, "_fmt", world.get(&this, "_style._fmt").await?)
            .await?;
        world.set(&this, "datefmt", datefmt.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:Formatter.formatTime`
fn formatter_format_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let datefmt = locals.take("datefmt");
        let ct = world
            .call(
                &this,
                "converter",
                Args::new([world.get(&record, "created").await?]),
            )
            .await?;
        let mut s = Val::None;
        if world.is_true(&datefmt).await? {
            s = call(
                world,
                "time:strftime",
                Args::new([datefmt.clone(), ct.clone()]),
            )
            .await?;
        } else {
            s = call(
                world,
                "time:strftime",
                Args::new([world.get(&this, "default_time_format").await?, ct.clone()]),
            )
            .await?;
            if world
                .is_true(&world.get(&this, "default_msec_format").await?)
                .await?
            {
                s = op(
                    world,
                    Op::Mod,
                    &world.get(&this, "default_msec_format").await?,
                    &Val::tuple([s.clone(), world.get(&record, "msecs").await?]),
                )
                .await?;
            }
        }
        Ok(s.clone())
    })
}

/// `logging:Formatter.formatException`
fn formatter_format_exception(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ei = locals.take("ei");
        let sio = call(world, "io:StringIO", Args::default()).await?;
        let tb = item(world, &ei, &Val::Int(2)).await?;
        call(
            world,
            "traceback:print_exception",
            Args::new([
                item(world, &ei, &Val::Int(0)).await?,
                item(world, &ei, &Val::Int(1)).await?,
                tb.clone(),
            ])
            .with("limit", Val::None)
            .with("file", sio.clone()),
        )
        .await?;
        let mut s = world.call(&sio, "getvalue", Args::default()).await?;
        world.call(&sio, "close", Args::default()).await?;
        if equal(
            world,
            &item(
                world,
                &s,
                &slice(world, Val::Int(-1), Val::None, Val::None).await?,
            )
            .await?,
            &text("\n"),
        )
        .await?
        {
            s = item(
                world,
                &s,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?;
        }
        Ok(s.clone())
    })
}

/// `logging:Formatter.usesTime`
fn formatter_uses_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "_style").await?,
                "usesTime",
                Args::default(),
            )
            .await
    })
}

/// `logging:Formatter.formatMessage`
fn formatter_format_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .call(
                &world.get(&this, "_style").await?,
                "format",
                Args::new([record.clone()]),
            )
            .await
    })
}

/// `logging:Formatter.formatStack`
fn formatter_format_stack(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let stack_info = locals.take("stack_info");
        Ok(stack_info.clone())
    })
}

/// `logging:Formatter.format`
fn formatter_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .set(
                &record,
                "message",
                world.call(&record, "getMessage", Args::default()).await?,
            )
            .await?;
        if world
            .is_true(&world.call(&this, "usesTime", Args::default()).await?)
            .await?
        {
            world
                .set(
                    &record,
                    "asctime",
                    world
                        .call(
                            &this,
                            "formatTime",
                            Args::new([record.clone(), world.get(&this, "datefmt").await?]),
                        )
                        .await?,
                )
                .await?;
        }
        let mut s = world
            .call(&this, "formatMessage", Args::new([record.clone()]))
            .await?;
        if world
            .is_true(&world.get(&record, "exc_info").await?)
            .await?
        {
            if !(world
                .is_true(&world.get(&record, "exc_text").await?)
                .await?)
            {
                world
                    .set(
                        &record,
                        "exc_text",
                        world
                            .call(
                                &this,
                                "formatException",
                                Args::new([world.get(&record, "exc_info").await?]),
                            )
                            .await?,
                    )
                    .await?;
            }
        }
        if world
            .is_true(&world.get(&record, "exc_text").await?)
            .await?
        {
            if !equal(
                world,
                &item(
                    world,
                    &s,
                    &slice(world, Val::Int(-1), Val::None, Val::None).await?,
                )
                .await?,
                &text("\n"),
            )
            .await?
            {
                s = op(world, Op::Add, &s, &text("\n")).await?;
            }
            s = op(world, Op::Add, &s, &world.get(&record, "exc_text").await?).await?;
        }
        if world
            .is_true(&world.get(&record, "stack_info").await?)
            .await?
        {
            if !equal(
                world,
                &item(
                    world,
                    &s,
                    &slice(world, Val::Int(-1), Val::None, Val::None).await?,
                )
                .await?,
                &text("\n"),
            )
            .await?
            {
                s = op(world, Op::Add, &s, &text("\n")).await?;
            }
            s = op(
                world,
                Op::Add,
                &s,
                &world
                    .call(
                        &this,
                        "formatStack",
                        Args::new([world.get(&record, "stack_info").await?]),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(s.clone())
    })
}

/// `logging:BufferingFormatter.__init__`
fn buffering_formatter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let linefmt = locals.take("linefmt");
        if world.is_true(&linefmt).await? {
            world.set(&this, "linefmt", linefmt.clone()).await?;
        } else {
            world
                .set(
                    &this,
                    "linefmt",
                    world.look_up("logging:_defaultFormatter").await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:BufferingFormatter.formatHeader`
fn buffering_formatter_format_header(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("")) })
}

/// `logging:BufferingFormatter.formatFooter`
fn buffering_formatter_format_footer(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("")) })
}

/// `logging:BufferingFormatter.format`
fn buffering_formatter_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let records = locals.take("records");
        let mut rv = text("");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([records.clone()])).await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            rv = op(
                world,
                Op::Add,
                &rv,
                &world
                    .call(&this, "formatHeader", Args::new([records.clone()]))
                    .await?,
            )
            .await?;
            let mut each_1 = Each::of(world, &records).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let record = thing_2;
                rv = op(
                    world,
                    Op::Add,
                    &rv,
                    &world
                        .call(
                            &world.get(&this, "linefmt").await?,
                            "format",
                            Args::new([record.clone()]),
                        )
                        .await?,
                )
                .await?;
            }
            rv = op(
                world,
                Op::Add,
                &rv,
                &world
                    .call(&this, "formatFooter", Args::new([records.clone()]))
                    .await?,
            )
            .await?;
        }
        Ok(rv.clone())
    })
}

/// `logging:Filter.__init__`
fn filter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        world.set(&this, "name", name.clone()).await?;
        world
            .set(
                &this,
                "nlen",
                call(world, "builtins:len", Args::new([name.clone()])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Filter.filter`
fn filter_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        if equal(world, &world.get(&this, "nlen").await?, &Val::Int(0)).await? {
            return Ok(Val::Bool(true));
        } else if equal(
            world,
            &world.get(&this, "name").await?,
            &world.get(&record, "name").await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        } else if !equal(
            world,
            &world
                .call(
                    &world.get(&record, "name").await?,
                    "find",
                    Args::new([
                        world.get(&this, "name").await?,
                        Val::Int(0),
                        world.get(&this, "nlen").await?,
                    ]),
                )
                .await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            equal(
                world,
                &item(
                    world,
                    &world.get(&record, "name").await?,
                    &world.get(&this, "nlen").await?,
                )
                .await?,
                &text("."),
            )
            .await?,
        ))
    })
}

/// `logging:Filterer.__init__`
fn filterer_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "filters", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `logging:Filterer.addFilter`
fn filterer_add_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let filter = locals.take("filter");
        if !(contains(world, &world.get(&this, "filters").await?, &filter).await?) {
            world
                .call(
                    &world.get(&this, "filters").await?,
                    "append",
                    Args::new([filter.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Filterer.removeFilter`
fn filterer_remove_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let filter = locals.take("filter");
        if contains(world, &world.get(&this, "filters").await?, &filter).await? {
            world
                .call(
                    &world.get(&this, "filters").await?,
                    "remove",
                    Args::new([filter.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Filterer.filter`
fn filterer_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut record = locals.take("record");
        let mut result = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "filters").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let f = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:hasattr",
                        Args::new([f.clone(), text("filter")]),
                    )
                    .await?,
                )
                .await?
            {
                result = world
                    .call(&f, "filter", Args::new([record.clone()]))
                    .await?;
            } else {
                result = world
                    .call(&f, "__call__", Args::new([record.clone()]))
                    .await?;
            }
            if !world.is_true(&result).await? {
                return Ok(Val::Bool(false));
            }
            if world
                .is_instance(&result, &world.look_up("logging:LogRecord").await?)
                .await?
            {
                record = result.clone();
            }
        }
        Ok(record.clone())
    })
}

/// `logging:_removeHandlerRef`
fn remove_handler_ref(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wr = locals.take("wr");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.look_up("logging:_handlerList").await?,
                world.look_up("logging:_lock").await?,
            ]),
        )
        .await?;
        let handlers = part_1;
        let lock = part_2;
        if world.is_true(&lock).await? && world.is_true(&handlers).await? {
            let scope_3 = lock.clone();
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let mut done_5 = block(async {
                    world
                        .call(&handlers, "remove", Args::new([wr.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                        done_5 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `logging:_addHandlerRef`
fn add_handler_ref(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handler = locals.take("handler");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("logging:_handlerList").await?,
                    "append",
                    Args::new([call(
                        world,
                        "weakref:ref",
                        Args::new([
                            handler.clone(),
                            world.look_up("logging:_removeHandlerRef").await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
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

/// `logging:getHandlerByName`
fn get_handler_by_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(
                &world.look_up("logging:_handlers").await?,
                "get",
                Args::new([name.clone()]),
            )
            .await
    })
}

/// `logging:getHandlerNames`
fn get_handler_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([world.look_up("logging:_handlers").await?]),
        )
        .await
    })
}

/// `logging:Handler.__init__`
fn handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .call(
                &world.look_up("logging:Filterer").await?,
                "__init__",
                Args::new([this.clone()]),
            )
            .await?;
        world.set(&this, "_name", Val::None).await?;
        world
            .set(
                &this,
                "level",
                call(world, "logging:_checkLevel", Args::new([level.clone()])).await?,
            )
            .await?;
        world.set(&this, "formatter", Val::None).await?;
        world.set(&this, "_closed", Val::Bool(false)).await?;
        call(world, "logging:_addHandlerRef", Args::new([this.clone()])).await?;
        world.call(&this, "createLock", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `logging:Handler.get_name`
fn handler_get_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_name").await
    })
}

/// `logging:Handler.set_name`
fn handler_set_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(
                world,
                &world.look_up("logging:_handlers").await?,
                &world.get(&this, "_name").await?,
            )
            .await?
            {
                remove_item(
                    world,
                    &world.look_up("logging:_handlers").await?,
                    &world.get(&this, "_name").await?,
                )
                .await?;
            }
            world.set(&this, "_name", name.clone()).await?;
            if world.is_true(&name).await? {
                let new_3 = this.clone();
                put_item(
                    world,
                    &world.look_up("logging:_handlers").await?,
                    &name,
                    new_3,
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
        Ok(Val::None)
    })
}

/// `logging:Handler.createLock`
fn handler_create_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        call(
            world,
            "logging:_register_at_fork_reinit_lock",
            Args::new([this.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `logging:Handler._at_fork_reinit`
fn handler_at_fork_reinit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "lock").await?,
                "_at_fork_reinit",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Handler.acquire`
fn handler_acquire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "lock").await?).await? {
            world
                .call(&world.get(&this, "lock").await?, "acquire", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Handler.release`
fn handler_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "lock").await?).await? {
            world
                .call(&world.get(&this, "lock").await?, "release", Args::default())
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Handler.setLevel`
fn handler_set_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .set(
                &this,
                "level",
                call(world, "logging:_checkLevel", Args::new([level.clone()])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Handler.format`
fn handler_format(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut fmt = Val::None;
        if world.is_true(&world.get(&this, "formatter").await?).await? {
            fmt = world.get(&this, "formatter").await?;
        } else {
            fmt = world.look_up("logging:_defaultFormatter").await?;
        }
        world
            .call(&fmt, "format", Args::new([record.clone()]))
            .await
    })
}

/// `logging:Handler.emit`
fn handler_emit(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:NotImplementedError",
                Args::new([text("emit must be implemented by Handler subclasses")]),
            )
            .await?,
        )
        .await);
    })
}

/// `logging:Handler.handle`
fn handler_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut record = locals.take("record");
        let rv = world
            .call(&this, "filter", Args::new([record.clone()]))
            .await?;
        if world
            .is_instance(&rv, &world.look_up("logging:LogRecord").await?)
            .await?
        {
            record = rv.clone();
        }
        if world.is_true(&rv).await? {
            let scope_1 = world.get(&this, "lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world
                    .call(&this, "emit", Args::new([record.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(rv.clone())
    })
}

/// `logging:Handler.setFormatter`
fn handler_set_formatter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let fmt = locals.take("fmt");
        world.set(&this, "formatter", fmt.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:Handler.flush`
fn handler_flush(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `logging:Handler.close`
fn handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_closed", Val::Bool(true)).await?;
            if world.is_true(&world.get(&this, "_name").await?).await?
                && (contains(
                    world,
                    &world.look_up("logging:_handlers").await?,
                    &world.get(&this, "_name").await?,
                )
                .await?)
            {
                remove_item(
                    world,
                    &world.look_up("logging:_handlers").await?,
                    &world.get(&this, "_name").await?,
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
        Ok(Val::None)
    })
}

/// `logging:Handler.handleError`
fn handler_handle_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        if world
            .is_true(&world.look_up("logging:raiseExceptions").await?)
            .await?
            && world.is_true(&world.look_up("sys:stderr").await?).await?
        {
            let mut exc = call(world, "sys:exception", Args::default()).await?;
            let mut done_1 = block(async {
call(world, "sys:stderr.write", Args::new([text("--- Logging error ---\n")])).await?;
call(world, "traceback:print_exception", Args::new([exc.clone()]).with("limit", Val::None).with("file", world.look_up("sys:stderr").await?)).await?;
call(world, "sys:stderr.write", Args::new([text("Call stack:\n")])).await?;
let mut frame = world.get(&exc, "__traceback__.tb_frame").await?;
while world.is_true(&frame).await? && (equal(world, &call(world, "posixpath:dirname", Args::new([world.get(&frame, "f_code.co_filename").await?])).await?, &item(world, &world.look_up("logging:__path__").await?, &Val::Int(0)).await?).await?) {
frame = world.get(&frame, "f_back").await?;
}
if world.is_true(&frame).await? {
call(world, "traceback:print_stack", Args::new([frame.clone()]).with("file", world.look_up("sys:stderr").await?)).await?;
}
else {
call(world, "sys:stderr.write", Args::new([op(world, Op::Mod, &text("Logged from file %s, line %s\n"), &Val::tuple([world.get(&record, "filename").await?, world.get(&record, "lineno").await?])).await?])).await?;
}
let mut done_2 = block(async {
call(world, "sys:stderr.write", Args::new([op(world, Op::Mod, &text("Message: %r\nArguments: %s\n"), &Val::tuple([world.get(&record, "msg").await?, world.get(&record, "args").await?])).await?])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.name("builtins:RecursionError")?).await? {
done_2 = block(async {
return Err(error_3.clone());
}).await;
} else if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
done_2 = block(async {
call(world, "sys:stderr.write", Args::new([text("Unable to print the message and arguments - possible formatting error.\nUse the traceback above to help find the error.\n")])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_2? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
            if let Err(error_4) = &done_1 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            let end_5 = block(async {
                exc = Val::None;
                Ok(Flow::Next)
            })
            .await?;
            match end_5 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `logging:Handler.__repr__`
fn handler_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = call(
            world,
            "logging:getLevelName",
            Args::new([world.get(&this, "level").await?]),
        )
        .await?;
        op(
            world,
            Op::Mod,
            &text("<%s (%s)>"),
            &Val::tuple([world.get(&this, "__class__.__name__").await?, level.clone()]),
        )
        .await
    })
}

/// `logging:StreamHandler.__init__`
fn stream_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut stream = locals.take("stream");
        world
            .call(
                &world.look_up("logging:Handler").await?,
                "__init__",
                Args::new([this.clone()]),
            )
            .await?;
        if stream.is_none() {
            stream = world.look_up("sys:stderr").await?;
        }
        world.set(&this, "stream", stream.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:StreamHandler.flush`
fn stream_handler_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "stream").await?).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:hasattr",
                            Args::new([world.get(&this, "stream").await?, text("flush")]),
                        )
                        .await?,
                    )
                    .await?
            {
                world
                    .call(&world.get(&this, "stream").await?, "flush", Args::default())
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
        Ok(Val::None)
    })
}

/// `logging:StreamHandler.emit`
fn stream_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let msg = world
                .call(&this, "format", Args::new([record.clone()]))
                .await?;
            let stream = world.get(&this, "stream").await?;
            world
                .call(
                    &stream,
                    "write",
                    Args::new([
                        op(world, Op::Add, &msg, &world.get(&this, "terminator").await?).await?,
                    ]),
                )
                .await?;
            world.call(&this, "flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RecursionError")?).await? {
                done_1 = block(async {
                    return Err(error_2.clone());
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(&this, "handleError", Args::new([record.clone()]))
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

/// `logging:StreamHandler.setStream`
fn stream_handler_set_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        let mut result = Val::None;
        if is_same(&stream, &world.get(&this, "stream").await?) {
            result = Val::None;
        } else {
            result = world.get(&this, "stream").await?;
            let scope_1 = world.get(&this, "lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                world.call(&this, "flush", Args::default()).await?;
                world.set(&this, "stream", stream.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(result.clone())
    })
}

/// `logging:StreamHandler.__repr__`
fn stream_handler_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = call(
            world,
            "logging:getLevelName",
            Args::new([world.get(&this, "level").await?]),
        )
        .await?;
        let mut name = call(
            world,
            "builtins:getattr",
            Args::new([world.get(&this, "stream").await?, text("name"), text("")]),
        )
        .await?;
        name = call(world, "builtins:str", Args::new([name.clone()])).await?;
        if world.is_true(&name).await? {
            name = change(world, Op::Add, &name, &text(" ")).await?;
        }
        op(
            world,
            Op::Mod,
            &text("<%s %s(%s)>"),
            &Val::tuple([
                world.get(&this, "__class__.__name__").await?,
                name.clone(),
                level.clone(),
            ]),
        )
        .await
    })
}

/// `logging:FileHandler.__init__`
fn file_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut filename = locals.take("filename");
        let mode = locals.take("mode");
        let encoding = locals.take("encoding");
        let delay = locals.take("delay");
        let errors = locals.take("errors");
        filename = call(world, "os:fspath", Args::new([filename.clone()])).await?;
        world
            .set(
                &this,
                "baseFilename",
                call(world, "posixpath:abspath", Args::new([filename.clone()])).await?,
            )
            .await?;
        world.set(&this, "mode", mode.clone()).await?;
        world.set(&this, "encoding", encoding.clone()).await?;
        if !contains(world, &mode, &text("b")).await? {
            world
                .set(
                    &this,
                    "encoding",
                    call(world, "io:text_encoding", Args::new([encoding.clone()])).await?,
                )
                .await?;
        }
        world.set(&this, "errors", errors.clone()).await?;
        world.set(&this, "delay", delay.clone()).await?;
        world
            .set(&this, "_builtin_open", world.name("builtins:open")?)
            .await?;
        if world.is_true(&delay).await? {
            world
                .call(
                    &world.look_up("logging:Handler").await?,
                    "__init__",
                    Args::new([this.clone()]),
                )
                .await?;
            world.set(&this, "stream", Val::None).await?;
        } else {
            world
                .call(
                    &world.look_up("logging:StreamHandler").await?,
                    "__init__",
                    Args::new([
                        this.clone(),
                        world.call(&this, "_open", Args::default()).await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:FileHandler.close`
fn file_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let done_3 = block(async {
                if world.is_true(&world.get(&this, "stream").await?).await? {
                    let done_4 = block(async {
                        world.call(&this, "flush", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    let end_5 = block(async {
                        let stream = world.get(&this, "stream").await?;
                        world.set(&this, "stream", Val::None).await?;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:hasattr",
                                    Args::new([stream.clone(), text("close")]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            world.call(&stream, "close", Args::default()).await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await?;
                    match end_5 {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            let end_6 = block(async {
                world
                    .call(
                        &world.look_up("logging:StreamHandler").await?,
                        "close",
                        Args::new([this.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_6 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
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

/// `logging:FileHandler._open`
fn file_handler_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let open_func = world.get(&this, "_builtin_open").await?;
        world
            .call(
                &open_func,
                "__call__",
                Args::new([
                    world.get(&this, "baseFilename").await?,
                    world.get(&this, "mode").await?,
                ])
                .with("encoding", world.get(&this, "encoding").await?)
                .with("errors", world.get(&this, "errors").await?),
            )
            .await
    })
}

/// `logging:FileHandler.emit`
fn file_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        if world.get(&this, "stream").await?.is_none() {
            if (!equal(world, &world.get(&this, "mode").await?, &text("w")).await?)
                || !(world.is_true(&world.get(&this, "_closed").await?).await?)
            {
                world
                    .set(
                        &this,
                        "stream",
                        world.call(&this, "_open", Args::default()).await?,
                    )
                    .await?;
            }
        }
        if world.is_true(&world.get(&this, "stream").await?).await? {
            world
                .call(
                    &world.look_up("logging:StreamHandler").await?,
                    "emit",
                    Args::new([this.clone(), record.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:FileHandler.__repr__`
fn file_handler_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = call(
            world,
            "logging:getLevelName",
            Args::new([world.get(&this, "level").await?]),
        )
        .await?;
        op(
            world,
            Op::Mod,
            &text("<%s %s (%s)>"),
            &Val::tuple([
                world.get(&this, "__class__.__name__").await?,
                world.get(&this, "baseFilename").await?,
                level.clone(),
            ]),
        )
        .await
    })
}

/// `logging:_StderrHandler.__init__`
fn stderr_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .call(
                &world.look_up("logging:Handler").await?,
                "__init__",
                Args::new([this.clone(), level.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:_StderrHandler.stream`
fn stderr_handler_stream(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world.look_up("sys:stderr").await
    })
}

/// `logging:PlaceHolder.__init__`
fn place_holder_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let alogger = locals.take("alogger");
        world
            .set(&this, "loggerMap", {
                let new_1 = NewDict::default();
                new_1.put(alogger.clone(), Val::None);
                new_1.done()
            })
            .await?;
        Ok(Val::None)
    })
}

/// `logging:PlaceHolder.append`
fn place_holder_append(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let alogger = locals.take("alogger");
        if !contains(world, &world.get(&this, "loggerMap").await?, &alogger).await? {
            let new_1 = Val::None;
            put_item(
                world,
                &world.get(&this, "loggerMap").await?,
                &alogger,
                new_1,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:setLoggerClass`
fn set_logger_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let klass = locals.take("klass");
        if !equal(world, &klass, &world.look_up("logging:Logger").await?).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([klass.clone(), world.look_up("logging:Logger").await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([op(
                            world,
                            Op::Add,
                            &text("logger not derived from logging.Logger: "),
                            &world.get(&klass, "__name__").await?,
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await);
            }
        }
        put_global(world, "logging", "_loggerClass", klass.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:getLoggerClass`
fn get_logger_class(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world.look_up("logging:_loggerClass").await
    })
}

/// `logging:Manager.__init__`
fn manager_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let rootnode = locals.take("rootnode");
        world.set(&this, "root", rootnode.clone()).await?;
        world.set(&this, "disable", Val::Int(0)).await?;
        world
            .set(&this, "emittedNoHandlerWarning", Val::Bool(false))
            .await?;
        world
            .set(&this, "loggerDict", NewDict::default().done())
            .await?;
        world.set(&this, "loggerClass", Val::None).await?;
        world.set(&this, "logRecordFactory", Val::None).await?;
        Ok(Val::None)
    })
}

/// `logging:Manager.disable`
fn manager_disable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_disable").await
    })
}

/// `logging:Manager.disable.setter`
fn manager_disable_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        world
            .set(
                &this,
                "_disable",
                call(world, "logging:_checkLevel", Args::new([value.clone()])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Manager.getLogger`
fn manager_get_logger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let mut rv = Val::None;
        if !(world
            .is_instance(&name, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([text("A logger name must be a string")]),
                )
                .await?,
            )
            .await);
        }
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(world, &world.get(&this, "loggerDict").await?, &name).await? {
                rv = item(world, &world.get(&this, "loggerDict").await?, &name).await?;
                if world
                    .is_instance(&rv, &world.look_up("logging:PlaceHolder").await?)
                    .await?
                {
                    let ph = rv.clone();
                    rv = world
                        .call(
                            &{
                                let first_3 = world.get(&this, "loggerClass").await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    world.look_up("logging:_loggerClass").await?
                                }
                            },
                            "__call__",
                            Args::new([name.clone()]),
                        )
                        .await?;
                    world.set(&rv, "manager", this.clone()).await?;
                    let new_4 = rv.clone();
                    put_item(world, &world.get(&this, "loggerDict").await?, &name, new_4).await?;
                    world
                        .call(&this, "_fixupChildren", Args::new([ph.clone(), rv.clone()]))
                        .await?;
                    world
                        .call(&this, "_fixupParents", Args::new([rv.clone()]))
                        .await?;
                }
            } else {
                rv = world
                    .call(
                        &{
                            let first_5 = world.get(&this, "loggerClass").await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                world.look_up("logging:_loggerClass").await?
                            }
                        },
                        "__call__",
                        Args::new([name.clone()]),
                    )
                    .await?;
                world.set(&rv, "manager", this.clone()).await?;
                let new_6 = rv.clone();
                put_item(world, &world.get(&this, "loggerDict").await?, &name, new_6).await?;
                world
                    .call(&this, "_fixupParents", Args::new([rv.clone()]))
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
        Ok(rv.clone())
    })
}

/// `logging:Manager.setLoggerClass`
fn manager_set_logger_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let klass = locals.take("klass");
        if !equal(world, &klass, &world.look_up("logging:Logger").await?).await? {
            if !(world
                .is_true(
                    &call(
                        world,
                        "builtins:issubclass",
                        Args::new([klass.clone(), world.look_up("logging:Logger").await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([op(
                            world,
                            Op::Add,
                            &text("logger not derived from logging.Logger: "),
                            &world.get(&klass, "__name__").await?,
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await);
            }
        }
        world.set(&this, "loggerClass", klass.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:Manager.setLogRecordFactory`
fn manager_set_log_record_factory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let factory = locals.take("factory");
        world
            .set(&this, "logRecordFactory", factory.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Manager._fixupParents`
fn manager_fixup_parents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let alogger = locals.take("alogger");
        let name = world.get(&alogger, "name").await?;
        let mut i = world.call(&name, "rfind", Args::new([text(".")])).await?;
        let mut rv = Val::None;
        let mut obj = Val::None;
        while (ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && !world.is_true(&rv).await?
        {
            let substr = item(
                world,
                &name,
                &slice(world, Val::None, i.clone(), Val::None).await?,
            )
            .await?;
            if !contains(world, &world.get(&this, "loggerDict").await?, &substr).await? {
                let new_1 =
                    call(world, "logging:PlaceHolder", Args::new([alogger.clone()])).await?;
                put_item(
                    world,
                    &world.get(&this, "loggerDict").await?,
                    &substr,
                    new_1,
                )
                .await?;
            } else {
                obj = item(world, &world.get(&this, "loggerDict").await?, &substr).await?;
                if world
                    .is_instance(&obj, &world.look_up("logging:Logger").await?)
                    .await?
                {
                    rv = obj.clone();
                } else {
                    if !(world
                        .is_instance(&obj, &world.look_up("logging:PlaceHolder").await?)
                        .await?)
                    {
                        return Err(raised(
                            world,
                            &call(world, "builtins:AssertionError", Args::default()).await?,
                        )
                        .await);
                    }
                    world
                        .call(&obj, "append", Args::new([alogger.clone()]))
                        .await?;
                }
            }
            i = world
                .call(
                    &name,
                    "rfind",
                    Args::new([
                        text("."),
                        Val::Int(0),
                        op(world, Op::Sub, &i, &Val::Int(1)).await?,
                    ]),
                )
                .await?;
        }
        if !world.is_true(&rv).await? {
            rv = world.get(&this, "root").await?;
        }
        world.set(&alogger, "parent", rv.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:Manager._fixupChildren`
fn manager_fixup_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ph = locals.take("ph");
        let alogger = locals.take("alogger");
        let name = world.get(&alogger, "name").await?;
        let namelen = call(world, "builtins:len", Args::new([name.clone()])).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&world.get(&ph, "loggerMap").await?, "keys", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let c = thing_2;
            if !equal(
                world,
                &item(
                    world,
                    &world.get(&c, "parent.name").await?,
                    &slice(world, Val::None, namelen.clone(), Val::None).await?,
                )
                .await?,
                &name,
            )
            .await?
            {
                world
                    .set(&alogger, "parent", world.get(&c, "parent").await?)
                    .await?;
                world.set(&c, "parent", alogger.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `logging:Manager._clear_cache`
fn manager_clear_cache(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "loggerDict").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let logger = thing_4;
                if world
                    .is_instance(&logger, &world.look_up("logging:Logger").await?)
                    .await?
                {
                    world
                        .call(
                            &world.get(&logger, "_cache").await?,
                            "clear",
                            Args::default(),
                        )
                        .await?;
                }
            }
            world
                .call(
                    &world.get(&this, "root._cache").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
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

/// `logging:Logger.__init__`
fn logger_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        let level = locals.take("level");
        world
            .call(
                &world.look_up("logging:Filterer").await?,
                "__init__",
                Args::new([this.clone()]),
            )
            .await?;
        world.set(&this, "name", name.clone()).await?;
        world
            .set(
                &this,
                "level",
                call(world, "logging:_checkLevel", Args::new([level.clone()])).await?,
            )
            .await?;
        world.set(&this, "parent", Val::None).await?;
        world.set(&this, "propagate", Val::Bool(true)).await?;
        world.set(&this, "handlers", list(vec![])).await?;
        world.set(&this, "disabled", Val::Bool(false)).await?;
        world
            .set(&this, "_cache", NewDict::default().done())
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.setLevel`
fn logger_set_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .set(
                &this,
                "level",
                call(world, "logging:_checkLevel", Args::new([level.clone()])).await?,
            )
            .await?;
        world
            .call(
                &world.get(&this, "manager").await?,
                "_clear_cache",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.debug`
fn logger_debug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "isEnabledFor",
                        Args::new([world.look_up("logging:DEBUG").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_log",
                    Args::new([
                        world.look_up("logging:DEBUG").await?,
                        msg.clone(),
                        args_.clone(),
                    ])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.info`
fn logger_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "isEnabledFor",
                        Args::new([world.look_up("logging:INFO").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_log",
                    Args::new([
                        world.look_up("logging:INFO").await?,
                        msg.clone(),
                        args_.clone(),
                    ])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.warning`
fn logger_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "isEnabledFor",
                        Args::new([world.look_up("logging:WARNING").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_log",
                    Args::new([
                        world.look_up("logging:WARNING").await?,
                        msg.clone(),
                        args_.clone(),
                    ])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.warn`
fn logger_warn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "warnings:warn",
            Args::new([
                text("The 'warn' method is deprecated, use 'warning' instead"),
                world.name("builtins:DeprecationWarning")?,
                Val::Int(2),
            ]),
        )
        .await?;
        world
            .call(
                &this,
                "warning",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.error`
fn logger_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "isEnabledFor",
                        Args::new([world.look_up("logging:ERROR").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_log",
                    Args::new([
                        world.look_up("logging:ERROR").await?,
                        msg.clone(),
                        args_.clone(),
                    ])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.exception`
fn logger_exception(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let exc_info = locals.take("exc_info");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "error",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .with("exc_info", exc_info.clone())
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.critical`
fn logger_critical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "isEnabledFor",
                        Args::new([world.look_up("logging:CRITICAL").await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_log",
                    Args::new([
                        world.look_up("logging:CRITICAL").await?,
                        msg.clone(),
                        args_.clone(),
                    ])
                    .all_named(&kwargs, world)
                    .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.fatal`
fn logger_fatal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "critical",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.log`
fn logger_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if !(world
            .is_instance(&level, &world.name("builtins:int")?)
            .await?)
        {
            if world
                .is_true(&world.look_up("logging:raiseExceptions").await?)
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:TypeError",
                        Args::new([text("level must be an integer")]),
                    )
                    .await?,
                )
                .await);
            } else {
                return Ok(Val::None);
            }
        }
        if world
            .is_true(
                &world
                    .call(&this, "isEnabledFor", Args::new([level.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_log",
                    Args::new([level.clone(), msg.clone(), args_.clone()])
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.makeRecord`
fn logger_make_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let level = locals.take("level");
        let fn_ = locals.take("fn");
        let lno = locals.take("lno");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let exc_info = locals.take("exc_info");
        let func = locals.take("func");
        let extra = locals.take("extra");
        let sinfo = locals.take("sinfo");
        let rv = call(
            world,
            "logging:_logRecordFactory",
            Args::new([
                name.clone(),
                level.clone(),
                fn_.clone(),
                lno.clone(),
                msg.clone(),
                args_.clone(),
                exc_info.clone(),
                func.clone(),
                sinfo.clone(),
            ]),
        )
        .await?;
        if !extra.is_none() {
            let mut each_1 = Each::of(world, &extra).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let key = thing_2;
                if (contains(world, &list(vec![text("message"), text("asctime")]), &key).await?)
                    || (contains(world, &world.get(&rv, "__dict__").await?, &key).await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:KeyError",
                            Args::new([op(
                                world,
                                Op::Mod,
                                &text("Attempt to overwrite %r in LogRecord"),
                                &key,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await);
                }
                let new_3 = item(world, &extra, &key).await?;
                put_item(world, &world.get(&rv, "__dict__").await?, &key, new_3).await?;
            }
        }
        Ok(rv.clone())
    })
}

/// `logging:Logger._log`
fn logger_log_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let mut exc_info = locals.take("exc_info");
        let extra = locals.take("extra");
        let stack_info = locals.take("stack_info");
        let stacklevel = locals.take("stacklevel");
        let mut sinfo = Val::None;
        let mut fn_ = Val::None;
        let mut lno = Val::None;
        let mut func = Val::None;
        if world
            .is_true(&world.look_up("logging:_srcfile").await?)
            .await?
        {
            let mut done_1 = block(async {
                let [part_2, part_3, part_4, part_5] = unpack(
                    world,
                    &world
                        .call(
                            &this,
                            "findCaller",
                            Args::new([stack_info.clone(), stacklevel.clone()]),
                        )
                        .await?,
                )
                .await?;
                fn_ = part_2;
                lno = part_3;
                func = part_4;
                sinfo = part_5;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async {
                        let [part_7, part_8, part_9] = unpack(
                            world,
                            &Val::tuple([
                                text("(unknown file)"),
                                Val::Int(0),
                                text("(unknown function)"),
                            ]),
                        )
                        .await?;
                        fn_ = part_7;
                        lno = part_8;
                        func = part_9;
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
        } else {
            let [part_10, part_11, part_12] = unpack(
                world,
                &Val::tuple([
                    text("(unknown file)"),
                    Val::Int(0),
                    text("(unknown function)"),
                ]),
            )
            .await?;
            fn_ = part_10;
            lno = part_11;
            func = part_12;
        }
        if world.is_true(&exc_info).await? {
            if world
                .is_instance(&exc_info, &world.name("builtins:BaseException")?)
                .await?
            {
                exc_info = Val::tuple([
                    call(world, "builtins:type", Args::new([exc_info.clone()])).await?,
                    exc_info.clone(),
                    world.get(&exc_info, "__traceback__").await?,
                ]);
            } else if !(world
                .is_instance(&exc_info, &world.name("builtins:tuple")?)
                .await?)
            {
                exc_info = call(world, "sys:exc_info", Args::default()).await?;
            }
        }
        let record = world
            .call(
                &this,
                "makeRecord",
                Args::new([
                    world.get(&this, "name").await?,
                    level.clone(),
                    fn_.clone(),
                    lno.clone(),
                    msg.clone(),
                    args_.clone(),
                    exc_info.clone(),
                    func.clone(),
                    extra.clone(),
                    sinfo.clone(),
                ]),
            )
            .await?;
        world
            .call(&this, "handle", Args::new([record.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.handle`
fn logger_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut record = locals.take("record");
        if world.is_true(&world.get(&this, "disabled").await?).await? {
            return Ok(Val::None);
        }
        let maybe_record = world
            .call(&this, "filter", Args::new([record.clone()]))
            .await?;
        if !world.is_true(&maybe_record).await? {
            return Ok(Val::None);
        }
        if world
            .is_instance(&maybe_record, &world.look_up("logging:LogRecord").await?)
            .await?
        {
            record = maybe_record.clone();
        }
        world
            .call(&this, "callHandlers", Args::new([record.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `logging:Logger.addHandler`
fn logger_add_handler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let hdlr = locals.take("hdlr");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(contains(world, &world.get(&this, "handlers").await?, &hdlr).await?) {
                world
                    .call(
                        &world.get(&this, "handlers").await?,
                        "append",
                        Args::new([hdlr.clone()]),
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
        Ok(Val::None)
    })
}

/// `logging:Logger.removeHandler`
fn logger_remove_handler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let hdlr = locals.take("hdlr");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(world, &world.get(&this, "handlers").await?, &hdlr).await? {
                world
                    .call(
                        &world.get(&this, "handlers").await?,
                        "remove",
                        Args::new([hdlr.clone()]),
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
        Ok(Val::None)
    })
}

/// `logging:Logger.hasHandlers`
fn logger_has_handlers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut c = this.clone();
        let mut rv = Val::Bool(false);
        while world.is_true(&c).await? {
            if world.is_true(&world.get(&c, "handlers").await?).await? {
                rv = Val::Bool(true);
                break;
            }
            if !(world.is_true(&world.get(&c, "propagate").await?).await?) {
                break;
            } else {
                c = world.get(&c, "parent").await?;
            }
        }
        Ok(rv.clone())
    })
}

/// `logging:Logger.callHandlers`
fn logger_call_handlers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut c = this.clone();
        let mut found = Val::Int(0);
        let mut hdlr = Val::None;
        while world.is_true(&c).await? {
            let mut each_1 = Each::of(world, &world.get(&c, "handlers").await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                hdlr = thing_2;
                found = op(world, Op::Add, &found, &Val::Int(1)).await?;
                if ordered(
                    world,
                    &world.get(&record, "levelno").await?,
                    &world.get(&hdlr, "level").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    world
                        .call(&hdlr, "handle", Args::new([record.clone()]))
                        .await?;
                }
            }
            if !(world.is_true(&world.get(&c, "propagate").await?).await?) {
                c = Val::None;
            } else {
                c = world.get(&c, "parent").await?;
            }
        }
        if equal(world, &found, &Val::Int(0)).await? {
            if world
                .is_true(&world.look_up("logging:lastResort").await?)
                .await?
            {
                if ordered(
                    world,
                    &world.get(&record, "levelno").await?,
                    &world
                        .get(&world.look_up("logging:lastResort").await?, "level")
                        .await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    world
                        .call(
                            &world.look_up("logging:lastResort").await?,
                            "handle",
                            Args::new([record.clone()]),
                        )
                        .await?;
                }
            } else if world
                .is_true(&world.look_up("logging:raiseExceptions").await?)
                .await?
                && !(world
                    .is_true(&world.get(&this, "manager.emittedNoHandlerWarning").await?)
                    .await?)
            {
                call(
                    world,
                    "sys:stderr.write",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("No handlers could be found for logger \"%s\"\n"),
                        &world.get(&this, "name").await?,
                    )
                    .await?]),
                )
                .await?;
                let new_3 = Val::Bool(true);
                world
                    .set(
                        &world.get(&this, "manager").await?,
                        "emittedNoHandlerWarning",
                        new_3,
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `logging:Logger.getEffectiveLevel`
fn logger_get_effective_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut logger = this.clone();
        while world.is_true(&logger).await? {
            if world.is_true(&world.get(&logger, "level").await?).await? {
                return world.get(&logger, "level").await;
            }
            logger = world.get(&logger, "parent").await?;
        }
        world.look_up("logging:NOTSET").await
    })
}

/// `logging:Logger.isEnabledFor`
fn logger_is_enabled_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        if world.is_true(&world.get(&this, "disabled").await?).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                item(world, &world.get(&this, "_cache").await?, &level).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyError")?).await? {
                done_1 = block(async {
                    let mut is_enabled = Val::None;
                    let scope_3 = world.look_up("logging:_lock").await?;
                    enter(world, &scope_3).await?;
                    let done_4 = block(async {
                        if ordered(
                            world,
                            &world.get(&this, "manager.disable").await?,
                            &level,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?
                        {
                            let value_5 = Val::Bool(false);
                            is_enabled = value_5.clone();
                            let new_6 = value_5.clone();
                            put_item(world, &world.get(&this, "_cache").await?, &level, new_6)
                                .await?;
                        } else {
                            let value_7 = Val::Bool(
                                ordered(
                                    world,
                                    &level,
                                    &world
                                        .call(&this, "getEffectiveLevel", Args::default())
                                        .await?,
                                    std::cmp::Ordering::is_ge,
                                )
                                .await?,
                            );
                            is_enabled = value_7.clone();
                            let new_8 = value_7.clone();
                            put_item(world, &world.get(&this, "_cache").await?, &level, new_8)
                                .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_3, done_4).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    return Ok(Flow::Return(is_enabled.clone()));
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

/// `logging:Logger.getChild`
fn logger_get_child(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut suffix = locals.take("suffix");
        if !is_same(&world.get(&this, "root").await?, &this) {
            suffix = world
                .call(
                    &text("."),
                    "join",
                    Args::new([Val::tuple([
                        world.get(&this, "name").await?,
                        suffix.clone(),
                    ])]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&this, "manager").await?,
                "getLogger",
                Args::new([suffix.clone()]),
            )
            .await
    })
}

/// `logging:Logger.getChildren`
fn logger_get_children(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let hierlevel = world.closure(
            "logging:Logger.getChildren.<locals>._hierlevel",
            &[],
            logger_get_children_hierlevel,
            vec![Param {
                name: "logger",
                kind: "",
                default: None,
            }],
            &[],
        );
        let d = world.get(&this, "manager.loggerDict").await?;
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:set",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 =
                            Each::of(world, &world.call(&d, "values", Args::default()).await?)
                                .await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let item_ = thing_5;
                            if !(world
                                .is_instance(&item_, &world.look_up("logging:Logger").await?)
                                .await?
                                && (is_same(&world.get(&item_, "parent").await?, &this))
                                && (equal(
                                    world,
                                    &world
                                        .call(&hierlevel, "__call__", Args::new([item_.clone()]))
                                        .await?,
                                    &op(
                                        world,
                                        Op::Add,
                                        &Val::Int(1),
                                        &world
                                            .call(
                                                &hierlevel,
                                                "__call__",
                                                Args::new([world.get(&item_, "parent").await?]),
                                            )
                                            .await?,
                                    )
                                    .await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            all_3.push(item_.clone());
                        }
                        all_3
                    })]),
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

/// `logging:Logger.getChildren.<locals>._hierlevel`
fn logger_get_children_hierlevel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let logger = locals.take("logger");
        if is_same(&logger, &world.get(&logger, "manager.root").await?) {
            return Ok(Val::Int(0));
        }
        op(
            world,
            Op::Add,
            &Val::Int(1),
            &world
                .call(
                    &world.get(&logger, "name").await?,
                    "count",
                    Args::new([text(".")]),
                )
                .await?,
        )
        .await
    })
}

/// `logging:Logger.__repr__`
fn logger_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = call(
            world,
            "logging:getLevelName",
            Args::new([world
                .call(&this, "getEffectiveLevel", Args::default())
                .await?]),
        )
        .await?;
        op(
            world,
            Op::Mod,
            &text("<%s %s (%s)>"),
            &Val::tuple([
                world.get(&this, "__class__.__name__").await?,
                world.get(&this, "name").await?,
                level.clone(),
            ]),
        )
        .await
    })
}

/// `logging:Logger.__reduce__`
fn logger_reduce(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !is_same(
            &call(
                world,
                "logging:getLogger",
                Args::new([world.get(&this, "name").await?]),
            )
            .await?,
            &this,
        ) {
            let pickle = world.look_up("pickle").await?;
            return Err(raised(
                world,
                &world
                    .call(
                        &pickle,
                        "PicklingError",
                        Args::new([text("logger cannot be pickled")]),
                    )
                    .await?,
            )
            .await);
        }
        Ok(Val::tuple([
            world.look_up("logging:getLogger").await?,
            Val::tuple([world.get(&this, "name").await?]),
        ]))
    })
}

/// `logging:RootLogger.__init__`
fn root_logger_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .call(
                &world.look_up("logging:Logger").await?,
                "__init__",
                Args::new([this.clone(), text("root"), level.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:RootLogger.__reduce__`
fn root_logger_reduce(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::tuple([
            world.look_up("logging:getLogger").await?,
            Val::tuple([]),
        ]))
    })
}

/// `logging:LoggerAdapter.__init__`
fn logger_adapter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let logger = locals.take("logger");
        let extra = locals.take("extra");
        let merge_extra = locals.take("merge_extra");
        world.set(&this, "logger", logger.clone()).await?;
        world.set(&this, "extra", extra.clone()).await?;
        world.set(&this, "merge_extra", merge_extra.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.process`
fn logger_adapter_process(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let kwargs = locals.take("kwargs");
        if world
            .is_true(&world.get(&this, "merge_extra").await?)
            .await?
            && (!world
                .call(&kwargs, "get", Args::new([text("extra")]))
                .await?
                .is_none())
        {
            if !world.get(&this, "extra").await?.is_none() {
                put_item(world, &kwargs, &text("extra"), {
                    let new_1 = NewDict::default();
                    new_1.all(&world.get(&this, "extra").await?, world).await?;
                    new_1
                        .all(&item(world, &kwargs, &text("extra")).await?, world)
                        .await?;
                    new_1.done()
                })
                .await?;
            }
        } else {
            put_item(
                world,
                &kwargs,
                &text("extra"),
                world.get(&this, "extra").await?,
            )
            .await?;
        }
        Ok(Val::tuple([msg.clone(), kwargs.clone()]))
    })
}

/// `logging:LoggerAdapter.debug`
fn logger_adapter_debug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "log",
                Args::new([world.look_up("logging:DEBUG").await?, msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.info`
fn logger_adapter_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "log",
                Args::new([world.look_up("logging:INFO").await?, msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.warning`
fn logger_adapter_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "log",
                Args::new([world.look_up("logging:WARNING").await?, msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.warn`
fn logger_adapter_warn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "warnings:warn",
            Args::new([
                text("The 'warn' method is deprecated, use 'warning' instead"),
                world.name("builtins:DeprecationWarning")?,
                Val::Int(2),
            ]),
        )
        .await?;
        world
            .call(
                &this,
                "warning",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.error`
fn logger_adapter_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "log",
                Args::new([world.look_up("logging:ERROR").await?, msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.exception`
fn logger_adapter_exception(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let exc_info = locals.take("exc_info");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "log",
                Args::new([world.look_up("logging:ERROR").await?, msg.clone()])
                    .all(&args_, world)
                    .await?
                    .with("exc_info", exc_info.clone())
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.critical`
fn logger_adapter_critical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &this,
                "log",
                Args::new([world.look_up("logging:CRITICAL").await?, msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.log`
fn logger_adapter_log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        let mut msg = locals.take("msg");
        let args_ = locals.take("args");
        let mut kwargs = locals.take("kwargs");
        if world
            .is_true(
                &world
                    .call(&this, "isEnabledFor", Args::new([level.clone()]))
                    .await?,
            )
            .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &world
                    .call(&this, "process", Args::new([msg.clone(), kwargs.clone()]))
                    .await?,
            )
            .await?;
            msg = part_1;
            kwargs = part_2;
            world
                .call(
                    &world.get(&this, "logger").await?,
                    "log",
                    Args::new([level.clone(), msg.clone()])
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.isEnabledFor`
fn logger_adapter_is_enabled_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .call(
                &world.get(&this, "logger").await?,
                "isEnabledFor",
                Args::new([level.clone()]),
            )
            .await
    })
}

/// `logging:LoggerAdapter.setLevel`
fn logger_adapter_set_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        world
            .call(
                &world.get(&this, "logger").await?,
                "setLevel",
                Args::new([level.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.getEffectiveLevel`
fn logger_adapter_get_effective_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "logger").await?,
                "getEffectiveLevel",
                Args::default(),
            )
            .await
    })
}

/// `logging:LoggerAdapter.hasHandlers`
fn logger_adapter_has_handlers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "logger").await?,
                "hasHandlers",
                Args::default(),
            )
            .await
    })
}

/// `logging:LoggerAdapter._log`
fn logger_adapter_log_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let level = locals.take("level");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &world.get(&this, "logger").await?,
                "_log",
                Args::new([level.clone(), msg.clone(), args_.clone()])
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `logging:LoggerAdapter.manager`
fn logger_adapter_manager(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "logger.manager").await
    })
}

/// `logging:LoggerAdapter.manager.setter`
fn logger_adapter_manager_setter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let value = locals.take("value");
        let new_1 = value.clone();
        world
            .set(&world.get(&this, "logger").await?, "manager", new_1)
            .await?;
        Ok(Val::None)
    })
}

/// `logging:LoggerAdapter.name`
fn logger_adapter_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "logger.name").await
    })
}

/// `logging:LoggerAdapter.__repr__`
fn logger_adapter_repr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let logger = world.get(&this, "logger").await?;
        let level = call(
            world,
            "logging:getLevelName",
            Args::new([world
                .call(&logger, "getEffectiveLevel", Args::default())
                .await?]),
        )
        .await?;
        op(
            world,
            Op::Mod,
            &text("<%s %s (%s)>"),
            &Val::tuple([
                world.get(&this, "__class__.__name__").await?,
                world.get(&logger, "name").await?,
                level.clone(),
            ]),
        )
        .await
    })
}

/// `logging:basicConfig`
fn basic_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let scope_1 = world.look_up("logging:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
let force = world.call(&kwargs, "pop", Args::new([text("force"), Val::Bool(false)])).await?;
let mut encoding = world.call(&kwargs, "pop", Args::new([text("encoding"), Val::None])).await?;
let mut errors = world.call(&kwargs, "pop", Args::new([text("errors"), text("backslashreplace")])).await?;
let mut h = Val::None;
if world.is_true(&force).await? {
let mut each_3 = Each::of(world, &item(world, &world.get(&world.look_up("logging:root").await?, "handlers").await?, &slice(world, Val::None, Val::None, Val::None).await?).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
h = thing_4;
world.call(&world.look_up("logging:root").await?, "removeHandler", Args::new([h.clone()])).await?;
world.call(&h, "close", Args::default()).await?;
}
}
if equal(world, &call(world, "builtins:len", Args::new([world.get(&world.look_up("logging:root").await?, "handlers").await?])).await?, &Val::Int(0)).await? {
let mut handlers = world.call(&kwargs, "pop", Args::new([text("handlers"), Val::None])).await?;
if handlers.is_none() {
if (contains(world, &kwargs, &text("stream")).await?) && (contains(world, &kwargs, &text("filename")).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("'stream' and 'filename' should not be specified together")])).await?).await);
}
} else if (contains(world, &kwargs, &text("stream")).await?) || (contains(world, &kwargs, &text("filename")).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("'stream' or 'filename' should not be specified together with 'handlers'")])).await?).await);
}
if handlers.is_none() {
let filename = world.call(&kwargs, "pop", Args::new([text("filename"), Val::None])).await?;
let mode = world.call(&kwargs, "pop", Args::new([text("filemode"), text("a")])).await?;
if world.is_true(&filename).await? {
if contains(world, &mode, &text("b")).await? {
errors = Val::None;
}
else {
encoding = call(world, "io:text_encoding", Args::new([encoding.clone()])).await?;
}
h = call(world, "logging:FileHandler", Args::new([filename.clone(), mode.clone()]).with("encoding", encoding.clone()).with("errors", errors.clone())).await?;
}
else {
let stream = world.call(&kwargs, "pop", Args::new([text("stream"), Val::None])).await?;
h = call(world, "logging:StreamHandler", Args::new([stream.clone()])).await?;
}
handlers = list(vec![h.clone()]);
}
let dfs = world.call(&kwargs, "pop", Args::new([text("datefmt"), Val::None])).await?;
let style = world.call(&kwargs, "pop", Args::new([text("style"), text("%")])).await?;
if !contains(world, &world.look_up("logging:_STYLES").await?, &style).await? {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([op(world, Op::Mod, &text("Style must be one of: %s"), &world.call(&text(","), "join", Args::new([world.call(&world.look_up("logging:_STYLES").await?, "keys", Args::default()).await?])).await?).await?])).await?).await);
}
let fs = world.call(&kwargs, "pop", Args::new([text("format"), item(world, &item(world, &world.look_up("logging:_STYLES").await?, &style).await?, &Val::Int(1)).await?])).await?;
let fmt = call(world, "logging:Formatter", Args::new([fs.clone(), dfs.clone(), style.clone()])).await?;
let mut each_5 = Each::of(world, &handlers).await?;
while let Some(thing_6) = each_5.next(world).await? {
h = thing_6;
if world.get(&h, "formatter").await?.is_none() {
world.call(&h, "setFormatter", Args::new([fmt.clone()])).await?;
}
world.call(&world.look_up("logging:root").await?, "addHandler", Args::new([h.clone()])).await?;
}
let level = world.call(&kwargs, "pop", Args::new([text("level"), Val::None])).await?;
if !level.is_none() {
world.call(&world.look_up("logging:root").await?, "setLevel", Args::new([level.clone()])).await?;
}
if world.is_true(&kwargs).await? {
let keys = world.call(&text(", "), "join", Args::new([world.call(&kwargs, "keys", Args::default()).await?])).await?;
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([op(world, Op::Mod, &text("Unrecognised argument(s): %s"), &keys).await?])).await?).await);
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `logging:getLogger`
fn get_logger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if !world.is_true(&name).await?
            || (world
                .is_instance(&name, &world.name("builtins:str")?)
                .await?
                && (equal(
                    world,
                    &name,
                    &world
                        .get(&world.look_up("logging:root").await?, "name")
                        .await?,
                )
                .await?))
        {
            return world.look_up("logging:root").await;
        }
        world
            .call(
                &world
                    .get(&world.look_up("logging:Logger").await?, "manager")
                    .await?,
                "getLogger",
                Args::new([name.clone()]),
            )
            .await
    })
}

/// `logging:critical`
fn critical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .get(&world.look_up("logging:root").await?, "handlers")
                    .await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            call(world, "logging:basicConfig", Args::default()).await?;
        }
        world
            .call(
                &world.look_up("logging:root").await?,
                "critical",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:fatal`
fn fatal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "logging:critical",
            Args::new([msg.clone()])
                .all(&args_, world)
                .await?
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `logging:error`
fn error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .get(&world.look_up("logging:root").await?, "handlers")
                    .await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            call(world, "logging:basicConfig", Args::default()).await?;
        }
        world
            .call(
                &world.look_up("logging:root").await?,
                "error",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:exception`
fn exception(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let exc_info = locals.take("exc_info");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "logging:error",
            Args::new([msg.clone()])
                .all(&args_, world)
                .await?
                .with("exc_info", exc_info.clone())
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `logging:warning`
fn warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .get(&world.look_up("logging:root").await?, "handlers")
                    .await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            call(world, "logging:basicConfig", Args::default()).await?;
        }
        world
            .call(
                &world.look_up("logging:root").await?,
                "warning",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:warn`
fn warn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        call(
            world,
            "warnings:warn",
            Args::new([
                text("The 'warn' function is deprecated, use 'warning' instead"),
                world.name("builtins:DeprecationWarning")?,
                Val::Int(2),
            ]),
        )
        .await?;
        call(
            world,
            "logging:warning",
            Args::new([msg.clone()])
                .all(&args_, world)
                .await?
                .all_named(&kwargs, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `logging:info`
fn info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .get(&world.look_up("logging:root").await?, "handlers")
                    .await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            call(world, "logging:basicConfig", Args::default()).await?;
        }
        world
            .call(
                &world.look_up("logging:root").await?,
                "info",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:debug`
fn debug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .get(&world.look_up("logging:root").await?, "handlers")
                    .await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            call(world, "logging:basicConfig", Args::default()).await?;
        }
        world
            .call(
                &world.look_up("logging:root").await?,
                "debug",
                Args::new([msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:log`
fn log(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let msg = locals.take("msg");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if equal(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .get(&world.look_up("logging:root").await?, "handlers")
                    .await?]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?
        {
            call(world, "logging:basicConfig", Args::default()).await?;
        }
        world
            .call(
                &world.look_up("logging:root").await?,
                "log",
                Args::new([level.clone(), msg.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:disable`
fn disable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let level = locals.take("level");
        let new_1 = level.clone();
        world
            .set(
                &world
                    .get(&world.look_up("logging:root").await?, "manager")
                    .await?,
                "disable",
                new_1,
            )
            .await?;
        world
            .call(
                &world
                    .get(&world.look_up("logging:root").await?, "manager")
                    .await?,
                "_clear_cache",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging:shutdown`
fn shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handlerlist = locals.take("handlerList");
        let mut h = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:reversed",
                Args::new([item(
                    world,
                    &handlerlist,
                    &slice(world, Val::None, Val::None, Val::None).await?,
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let wr = thing_2;
            let mut done_3 = block(async {
                h = world.call(&wr, "__call__", Args::default()).await?;
                if world.is_true(&h).await? {
                    let mut done_4 = block(async {
                        world.call(&h, "acquire", Args::default()).await?;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([h.clone(), text("flushOnClose"), Val::Bool(true)]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            world.call(&h, "flush", Args::default()).await?;
                        }
                        world.call(&h, "close", Args::default()).await?;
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
                            done_4 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    let end_6 = block(async {
                        world.call(&h, "release", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await?;
                    match end_6 {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_3 {
                let error_7 = error_7.clone();
                {
                    done_3 = block(async {
                        if world
                            .is_true(&world.look_up("logging:raiseExceptions").await?)
                            .await?
                        {
                            return Err(error_7.clone());
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `logging:NullHandler.handle`
fn null_handler_handle(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `logging:NullHandler.emit`
fn null_handler_emit(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `logging:NullHandler.createLock`
fn null_handler_create_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "lock", Val::None).await?;
        Ok(Val::None)
    })
}

/// `logging:NullHandler._at_fork_reinit`
fn null_handler_at_fork_reinit(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `logging:_showwarning`
fn showwarning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let category = locals.take("category");
        let filename = locals.take("filename");
        let lineno = locals.take("lineno");
        let file = locals.take("file");
        let line = locals.take("line");
        if !file.is_none() {
            if !world
                .look_up("logging:_warnings_showwarning")
                .await?
                .is_none()
            {
                call(
                    world,
                    "logging:_warnings_showwarning",
                    Args::new([
                        message.clone(),
                        category.clone(),
                        filename.clone(),
                        lineno.clone(),
                        file.clone(),
                        line.clone(),
                    ]),
                )
                .await?;
            }
        } else {
            let s = call(
                world,
                "warnings:formatwarning",
                Args::new([
                    message.clone(),
                    category.clone(),
                    filename.clone(),
                    lineno.clone(),
                    line.clone(),
                ]),
            )
            .await?;
            let logger = call(world, "logging:getLogger", Args::new([text("py.warnings")])).await?;
            if !(world
                .is_true(&world.get(&logger, "handlers").await?)
                .await?)
            {
                world
                    .call(
                        &logger,
                        "addHandler",
                        Args::new([call(world, "logging:NullHandler", Args::default()).await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &logger,
                    "warning",
                    Args::new([call(world, "builtins:str", Args::new([s.clone()])).await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging:captureWarnings`
fn capture_warnings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let capture = locals.take("capture");
        if world.is_true(&capture).await? {
            if world
                .look_up("logging:_warnings_showwarning")
                .await?
                .is_none()
            {
                put_global(
                    world,
                    "logging",
                    "_warnings_showwarning",
                    world.look_up("warnings:showwarning").await?,
                )
                .await?;
                let new_1 = world.look_up("logging:_showwarning").await?;
                world
                    .set(&world.look_up("warnings").await?, "showwarning", new_1)
                    .await?;
            }
        } else if !world
            .look_up("logging:_warnings_showwarning")
            .await?
            .is_none()
        {
            let new_2 = world.look_up("logging:_warnings_showwarning").await?;
            world
                .set(&world.look_up("warnings").await?, "showwarning", new_2)
                .await?;
            put_global(world, "logging", "_warnings_showwarning", Val::None).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("logging:getLevelNamesMapping", get_level_names_mapping),
    code!("logging:getLevelName", get_level_name),
    code!("logging:addLevelName", add_level_name),
    code!("logging:<lambda>:167", lambda),
    code!("logging:currentframe", currentframe),
    code!("logging:_is_internal_frame", is_internal_frame),
    code!("logging:_checkLevel", check_level),
    code!("logging:_prepareFork", prepare_fork),
    code!("logging:_afterFork", after_fork),
    code!(
        "logging:_register_at_fork_reinit_lock",
        register_at_fork_reinit_lock
    ),
    code!(
        "logging:_register_at_fork_reinit_lock",
        register_at_fork_reinit_lock_2
    ),
    code!(
        "logging:_after_at_fork_child_reinit_locks",
        after_at_fork_child_reinit_locks
    ),
    code!("logging:LogRecord.__init__", log_record_init),
    code!("logging:LogRecord.__repr__", log_record_repr),
    code!("logging:LogRecord.getMessage", log_record_get_message),
    code!("logging:setLogRecordFactory", set_log_record_factory),
    code!("logging:getLogRecordFactory", get_log_record_factory),
    code!("logging:makeLogRecord", make_log_record),
    code!("logging:PercentStyle.__init__", percent_style_init),
    code!("logging:PercentStyle.usesTime", percent_style_uses_time),
    code!("logging:PercentStyle.validate", percent_style_validate),
    code!("logging:PercentStyle._format", percent_style_format),
    code!("logging:PercentStyle.format", percent_style_format_2),
    code!("logging:StrFormatStyle._format", str_format_style_format),
    code!("logging:StrFormatStyle.validate", str_format_style_validate),
    code!(
        "logging:StringTemplateStyle.__init__",
        string_template_style_init
    ),
    code!(
        "logging:StringTemplateStyle.usesTime",
        string_template_style_uses_time
    ),
    code!(
        "logging:StringTemplateStyle.validate",
        string_template_style_validate
    ),
    code!(
        "logging:StringTemplateStyle._format",
        string_template_style_format
    ),
    code!("logging:Formatter.__init__", formatter_init),
    code!("logging:Formatter.formatTime", formatter_format_time),
    code!(
        "logging:Formatter.formatException",
        formatter_format_exception
    ),
    code!("logging:Formatter.usesTime", formatter_uses_time),
    code!("logging:Formatter.formatMessage", formatter_format_message),
    code!("logging:Formatter.formatStack", formatter_format_stack),
    code!("logging:Formatter.format", formatter_format),
    code!(
        "logging:BufferingFormatter.__init__",
        buffering_formatter_init
    ),
    code!(
        "logging:BufferingFormatter.formatHeader",
        buffering_formatter_format_header
    ),
    code!(
        "logging:BufferingFormatter.formatFooter",
        buffering_formatter_format_footer
    ),
    code!(
        "logging:BufferingFormatter.format",
        buffering_formatter_format
    ),
    code!("logging:Filter.__init__", filter_init),
    code!("logging:Filter.filter", filter_filter),
    code!("logging:Filterer.__init__", filterer_init),
    code!("logging:Filterer.addFilter", filterer_add_filter),
    code!("logging:Filterer.removeFilter", filterer_remove_filter),
    code!("logging:Filterer.filter", filterer_filter),
    code!("logging:_removeHandlerRef", remove_handler_ref),
    code!("logging:_addHandlerRef", add_handler_ref),
    code!("logging:getHandlerByName", get_handler_by_name),
    code!("logging:getHandlerNames", get_handler_names),
    code!("logging:Handler.__init__", handler_init),
    code!("logging:Handler.get_name", handler_get_name),
    code!("logging:Handler.set_name", handler_set_name),
    code!("logging:Handler.createLock", handler_create_lock),
    code!("logging:Handler._at_fork_reinit", handler_at_fork_reinit),
    code!("logging:Handler.acquire", handler_acquire),
    code!("logging:Handler.release", handler_release),
    code!("logging:Handler.setLevel", handler_set_level),
    code!("logging:Handler.format", handler_format),
    code!("logging:Handler.emit", handler_emit),
    code!("logging:Handler.handle", handler_handle),
    code!("logging:Handler.setFormatter", handler_set_formatter),
    code!("logging:Handler.flush", handler_flush),
    code!("logging:Handler.close", handler_close),
    code!("logging:Handler.handleError", handler_handle_error),
    code!("logging:Handler.__repr__", handler_repr),
    code!("logging:StreamHandler.__init__", stream_handler_init),
    code!("logging:StreamHandler.flush", stream_handler_flush),
    code!("logging:StreamHandler.emit", stream_handler_emit),
    code!("logging:StreamHandler.setStream", stream_handler_set_stream),
    code!("logging:StreamHandler.__repr__", stream_handler_repr),
    code!("logging:FileHandler.__init__", file_handler_init),
    code!("logging:FileHandler.close", file_handler_close),
    code!("logging:FileHandler._open", file_handler_open),
    code!("logging:FileHandler.emit", file_handler_emit),
    code!("logging:FileHandler.__repr__", file_handler_repr),
    code!("logging:_StderrHandler.__init__", stderr_handler_init),
    code!("logging:_StderrHandler.stream", stderr_handler_stream),
    code!("logging:PlaceHolder.__init__", place_holder_init),
    code!("logging:PlaceHolder.append", place_holder_append),
    code!("logging:setLoggerClass", set_logger_class),
    code!("logging:getLoggerClass", get_logger_class),
    code!("logging:Manager.__init__", manager_init),
    code!("logging:Manager.disable", manager_disable),
    code!("logging:Manager.disable.setter", manager_disable_setter),
    code!("logging:Manager.getLogger", manager_get_logger),
    code!("logging:Manager.setLoggerClass", manager_set_logger_class),
    code!(
        "logging:Manager.setLogRecordFactory",
        manager_set_log_record_factory
    ),
    code!("logging:Manager._fixupParents", manager_fixup_parents),
    code!("logging:Manager._fixupChildren", manager_fixup_children),
    code!("logging:Manager._clear_cache", manager_clear_cache),
    code!("logging:Logger.__init__", logger_init),
    code!("logging:Logger.setLevel", logger_set_level),
    code!("logging:Logger.debug", logger_debug),
    code!("logging:Logger.info", logger_info),
    code!("logging:Logger.warning", logger_warning),
    code!("logging:Logger.warn", logger_warn),
    code!("logging:Logger.error", logger_error),
    code!("logging:Logger.exception", logger_exception),
    code!("logging:Logger.critical", logger_critical),
    code!("logging:Logger.fatal", logger_fatal),
    code!("logging:Logger.log", logger_log),
    code!("logging:Logger.makeRecord", logger_make_record),
    code!("logging:Logger._log", logger_log_2),
    code!("logging:Logger.handle", logger_handle),
    code!("logging:Logger.addHandler", logger_add_handler),
    code!("logging:Logger.removeHandler", logger_remove_handler),
    code!("logging:Logger.hasHandlers", logger_has_handlers),
    code!("logging:Logger.callHandlers", logger_call_handlers),
    code!(
        "logging:Logger.getEffectiveLevel",
        logger_get_effective_level
    ),
    code!("logging:Logger.isEnabledFor", logger_is_enabled_for),
    code!("logging:Logger.getChild", logger_get_child),
    code!("logging:Logger.getChildren", logger_get_children),
    code!("logging:Logger.__repr__", logger_repr),
    code!("logging:Logger.__reduce__", logger_reduce),
    code!("logging:RootLogger.__init__", root_logger_init),
    code!("logging:RootLogger.__reduce__", root_logger_reduce),
    code!("logging:LoggerAdapter.__init__", logger_adapter_init),
    code!("logging:LoggerAdapter.process", logger_adapter_process),
    code!("logging:LoggerAdapter.debug", logger_adapter_debug),
    code!("logging:LoggerAdapter.info", logger_adapter_info),
    code!("logging:LoggerAdapter.warning", logger_adapter_warning),
    code!("logging:LoggerAdapter.warn", logger_adapter_warn),
    code!("logging:LoggerAdapter.error", logger_adapter_error),
    code!("logging:LoggerAdapter.exception", logger_adapter_exception),
    code!("logging:LoggerAdapter.critical", logger_adapter_critical),
    code!("logging:LoggerAdapter.log", logger_adapter_log),
    code!(
        "logging:LoggerAdapter.isEnabledFor",
        logger_adapter_is_enabled_for
    ),
    code!("logging:LoggerAdapter.setLevel", logger_adapter_set_level),
    code!(
        "logging:LoggerAdapter.getEffectiveLevel",
        logger_adapter_get_effective_level
    ),
    code!(
        "logging:LoggerAdapter.hasHandlers",
        logger_adapter_has_handlers
    ),
    code!("logging:LoggerAdapter._log", logger_adapter_log_2),
    code!("logging:LoggerAdapter.manager", logger_adapter_manager),
    code!(
        "logging:LoggerAdapter.manager.setter",
        logger_adapter_manager_setter
    ),
    code!("logging:LoggerAdapter.name", logger_adapter_name),
    code!("logging:LoggerAdapter.__repr__", logger_adapter_repr),
    code!("logging:basicConfig", basic_config),
    code!("logging:getLogger", get_logger),
    code!("logging:critical", critical),
    code!("logging:fatal", fatal),
    code!("logging:error", error),
    code!("logging:exception", exception),
    code!("logging:warning", warning),
    code!("logging:warn", warn),
    code!("logging:info", info),
    code!("logging:debug", debug),
    code!("logging:log", log),
    code!("logging:disable", disable),
    code!("logging:shutdown", shutdown),
    code!("logging:NullHandler.handle", null_handler_handle),
    code!("logging:NullHandler.emit", null_handler_emit),
    code!("logging:NullHandler.createLock", null_handler_create_lock),
    code!(
        "logging:NullHandler._at_fork_reinit",
        null_handler_at_fork_reinit
    ),
    code!("logging:_showwarning", showwarning),
    code!("logging:captureWarnings", capture_warnings),
];
