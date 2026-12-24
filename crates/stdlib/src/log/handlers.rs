//! `logging.handlers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `logging.handlers:BaseRotatingHandler.__init__`
fn base_rotating_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let filename = locals.take("filename");
        let mode = locals.take("mode");
        let encoding = locals.take("encoding");
        let delay = locals.take("delay");
        let errors = locals.take("errors");
        call(
            world,
            "logging:FileHandler.__init__",
            Args::new([this.clone(), filename.clone()])
                .with("mode", mode.clone())
                .with("encoding", encoding.clone())
                .with("delay", delay.clone())
                .with("errors", errors.clone()),
        )
        .await?;
        world.set(&this, "mode", mode.clone()).await?;
        world.set(&this, "encoding", encoding.clone()).await?;
        world.set(&this, "errors", errors.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:BaseRotatingHandler.emit`
fn base_rotating_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            if world
                .is_true(
                    &world
                        .call(&this, "shouldRollover", Args::new([record.clone()]))
                        .await?,
                )
                .await?
            {
                world.call(&this, "doRollover", Args::default()).await?;
            }
            call(
                world,
                "logging:FileHandler.emit",
                Args::new([this.clone(), record.clone()]),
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

/// `logging.handlers:BaseRotatingHandler.rotation_filename`
fn base_rotating_handler_rotation_filename(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let default_name = locals.take("default_name");
        let mut result = Val::None;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([world.get(&this, "namer").await?]),
                )
                .await?,
            )
            .await?)
        {
            result = default_name.clone();
        } else {
            result = world
                .call(&this, "namer", Args::new([default_name.clone()]))
                .await?;
        }
        Ok(result.clone())
    })
}

/// `logging.handlers:BaseRotatingHandler.rotate`
fn base_rotating_handler_rotate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source = locals.take("source");
        let dest = locals.take("dest");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([world.get(&this, "rotator").await?]),
                )
                .await?,
            )
            .await?)
        {
            if world
                .is_true(&call(world, "posixpath:exists", Args::new([source.clone()])).await?)
                .await?
            {
                call(
                    world,
                    "os:rename",
                    Args::new([source.clone(), dest.clone()]),
                )
                .await?;
            }
        } else {
            world
                .call(&this, "rotator", Args::new([source.clone(), dest.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:RotatingFileHandler.__init__`
fn rotating_file_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let filename = locals.take("filename");
        let mut mode = locals.take("mode");
        let maxbytes = locals.take("maxBytes");
        let backupcount = locals.take("backupCount");
        let mut encoding = locals.take("encoding");
        let delay = locals.take("delay");
        let errors = locals.take("errors");
        if ordered(world, &maxbytes, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
            mode = text("a");
        }
        if !contains(world, &mode, &text("b")).await? {
            encoding = call(world, "io:text_encoding", Args::new([encoding.clone()])).await?;
        }
        world
            .call(
                &world
                    .look_up("logging.handlers:BaseRotatingHandler")
                    .await?,
                "__init__",
                Args::new([this.clone(), filename.clone(), mode.clone()])
                    .with("encoding", encoding.clone())
                    .with("delay", delay.clone())
                    .with("errors", errors.clone()),
            )
            .await?;
        world.set(&this, "maxBytes", maxbytes.clone()).await?;
        world.set(&this, "backupCount", backupcount.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:RotatingFileHandler.doRollover`
fn rotating_file_handler_do_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "stream").await?).await? {
            world
                .call(&world.get(&this, "stream").await?, "close", Args::default())
                .await?;
            world.set(&this, "stream", Val::None).await?;
        }
        if ordered(
            world,
            &world.get(&this, "backupCount").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let mut dfn = Val::None;
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "builtins:range",
                    Args::new([
                        op(
                            world,
                            Op::Sub,
                            &world.get(&this, "backupCount").await?,
                            &Val::Int(1),
                        )
                        .await?,
                        Val::Int(0),
                        Val::Int(-1),
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let i = thing_2;
                let sfn = world
                    .call(
                        &this,
                        "rotation_filename",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &text("%s.%d"),
                            &Val::tuple([world.get(&this, "baseFilename").await?, i.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                dfn = world
                    .call(
                        &this,
                        "rotation_filename",
                        Args::new([op(
                            world,
                            Op::Mod,
                            &text("%s.%d"),
                            &Val::tuple([
                                world.get(&this, "baseFilename").await?,
                                op(world, Op::Add, &i, &Val::Int(1)).await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                if world
                    .is_true(&call(world, "posixpath:exists", Args::new([sfn.clone()])).await?)
                    .await?
                {
                    if world
                        .is_true(&call(world, "posixpath:exists", Args::new([dfn.clone()])).await?)
                        .await?
                    {
                        call(world, "os:remove", Args::new([dfn.clone()])).await?;
                    }
                    call(world, "os:rename", Args::new([sfn.clone(), dfn.clone()])).await?;
                }
            }
            dfn = world
                .call(
                    &this,
                    "rotation_filename",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world.get(&this, "baseFilename").await?,
                        &text(".1"),
                    )
                    .await?]),
                )
                .await?;
            if world
                .is_true(&call(world, "posixpath:exists", Args::new([dfn.clone()])).await?)
                .await?
            {
                call(world, "os:remove", Args::new([dfn.clone()])).await?;
            }
            world
                .call(
                    &this,
                    "rotate",
                    Args::new([world.get(&this, "baseFilename").await?, dfn.clone()]),
                )
                .await?;
        }
        if !(world.is_true(&world.get(&this, "delay").await?).await?) {
            world
                .set(
                    &this,
                    "stream",
                    world.call(&this, "_open", Args::default()).await?,
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:RotatingFileHandler.shouldRollover`
fn rotating_file_handler_should_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        if world.get(&this, "stream").await?.is_none() {
            world
                .set(
                    &this,
                    "stream",
                    world.call(&this, "_open", Args::default()).await?,
                )
                .await?;
        }
        if ordered(
            world,
            &world.get(&this, "maxBytes").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let mut pos = Val::None;
            let mut done_1 = block(async {
                pos = world
                    .call(&world.get(&this, "stream").await?, "tell", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world.look_up("io:UnsupportedOperation").await?,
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
            if !world.is_true(&pos).await? {
                return Ok(Val::Bool(false));
            }
            let msg = op(
                world,
                Op::Mod,
                &text("%s\n"),
                &world
                    .call(&this, "format", Args::new([record.clone()]))
                    .await?,
            )
            .await?;
            if ordered(
                world,
                &op(
                    world,
                    Op::Add,
                    &pos,
                    &call(world, "builtins:len", Args::new([msg.clone()])).await?,
                )
                .await?,
                &world.get(&this, "maxBytes").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                if world
                    .is_true(
                        &call(
                            world,
                            "posixpath:exists",
                            Args::new([world.get(&this, "baseFilename").await?]),
                        )
                        .await?,
                    )
                    .await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "posixpath:isfile",
                                Args::new([world.get(&this, "baseFilename").await?]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    return Ok(Val::Bool(false));
                }
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `logging.handlers:TimedRotatingFileHandler.__init__`
fn timed_rotating_file_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut filename = locals.take("filename");
        let when = locals.take("when");
        let interval = locals.take("interval");
        let backupcount = locals.take("backupCount");
        let mut encoding = locals.take("encoding");
        let delay = locals.take("delay");
        let utc = locals.take("utc");
        let attime = locals.take("atTime");
        let errors = locals.take("errors");
        encoding = call(world, "io:text_encoding", Args::new([encoding.clone()])).await?;
        world
            .call(
                &world
                    .look_up("logging.handlers:BaseRotatingHandler")
                    .await?,
                "__init__",
                Args::new([this.clone(), filename.clone(), text("a")])
                    .with("encoding", encoding.clone())
                    .with("delay", delay.clone())
                    .with("errors", errors.clone()),
            )
            .await?;
        world
            .set(
                &this,
                "when",
                world.call(&when, "upper", Args::default()).await?,
            )
            .await?;
        world.set(&this, "backupCount", backupcount.clone()).await?;
        world.set(&this, "utc", utc.clone()).await?;
        world.set(&this, "atTime", attime.clone()).await?;
        let mut extmatch = Val::None;
        if equal(world, &world.get(&this, "when").await?, &text("S")).await? {
            world.set(&this, "interval", Val::Int(1)).await?;
            world
                .set(&this, "suffix", text("%Y-%m-%d_%H-%M-%S"))
                .await?;
            extmatch = text("(?<!\\d)\\d{4}-\\d{2}-\\d{2}_\\d{2}-\\d{2}-\\d{2}(?!\\d)");
        } else if equal(world, &world.get(&this, "when").await?, &text("M")).await? {
            world.set(&this, "interval", Val::Int(60)).await?;
            world.set(&this, "suffix", text("%Y-%m-%d_%H-%M")).await?;
            extmatch = text("(?<!\\d)\\d{4}-\\d{2}-\\d{2}_\\d{2}-\\d{2}(?!\\d)");
        } else if equal(world, &world.get(&this, "when").await?, &text("H")).await? {
            world
                .set(
                    &this,
                    "interval",
                    op(world, Op::Mul, &Val::Int(60), &Val::Int(60)).await?,
                )
                .await?;
            world.set(&this, "suffix", text("%Y-%m-%d_%H")).await?;
            extmatch = text("(?<!\\d)\\d{4}-\\d{2}-\\d{2}_\\d{2}(?!\\d)");
        } else if (equal(world, &world.get(&this, "when").await?, &text("D")).await?)
            || (equal(world, &world.get(&this, "when").await?, &text("MIDNIGHT")).await?)
        {
            world
                .set(
                    &this,
                    "interval",
                    op(
                        world,
                        Op::Mul,
                        &op(world, Op::Mul, &Val::Int(60), &Val::Int(60)).await?,
                        &Val::Int(24),
                    )
                    .await?,
                )
                .await?;
            world.set(&this, "suffix", text("%Y-%m-%d")).await?;
            extmatch = text("(?<!\\d)\\d{4}-\\d{2}-\\d{2}(?!\\d)");
        } else if world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "when").await?,
                        "startswith",
                        Args::new([text("W")]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .set(
                    &this,
                    "interval",
                    op(
                        world,
                        Op::Mul,
                        &op(
                            world,
                            Op::Mul,
                            &op(world, Op::Mul, &Val::Int(60), &Val::Int(60)).await?,
                            &Val::Int(24),
                        )
                        .await?,
                        &Val::Int(7),
                    )
                    .await?,
                )
                .await?;
            if !equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "when").await?]),
                )
                .await?,
                &Val::Int(2),
            )
            .await?
            {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([op(world, Op::Mod, &text("You must specify a day for weekly rollover from 0 to 6 (0 is Monday): %s"), &world.get(&this, "when").await?).await?])).await?).await);
            }
            if (ordered(
                world,
                &item(world, &world.get(&this, "when").await?, &Val::Int(1)).await?,
                &text("0"),
                std::cmp::Ordering::is_lt,
            )
            .await?)
                || (ordered(
                    world,
                    &item(world, &world.get(&this, "when").await?, &Val::Int(1)).await?,
                    &text("6"),
                    std::cmp::Ordering::is_gt,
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
                            &text("Invalid day specified for weekly rollover: %s"),
                            &world.get(&this, "when").await?,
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
                    "dayOfWeek",
                    call(
                        world,
                        "builtins:int",
                        Args::new([
                            item(world, &world.get(&this, "when").await?, &Val::Int(1)).await?
                        ]),
                    )
                    .await?,
                )
                .await?;
            world.set(&this, "suffix", text("%Y-%m-%d")).await?;
            extmatch = text("(?<!\\d)\\d{4}-\\d{2}-\\d{2}(?!\\d)");
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([op(
                        world,
                        Op::Mod,
                        &text("Invalid rollover interval specified: %s"),
                        &world.get(&this, "when").await?,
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
                "extMatch",
                call(
                    world,
                    "re:compile",
                    Args::new([extmatch.clone(), world.look_up("re:ASCII").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "interval",
                op(
                    world,
                    Op::Mul,
                    &world.get(&this, "interval").await?,
                    &interval,
                )
                .await?,
            )
            .await?;
        filename = world.get(&this, "baseFilename").await?;
        let mut t = Val::None;
        if world
            .is_true(&call(world, "posixpath:exists", Args::new([filename.clone()])).await?)
            .await?
        {
            t = call(
                world,
                "builtins:int",
                Args::new([world
                    .get(
                        &call(world, "os:stat", Args::new([filename.clone()])).await?,
                        "st_mtime",
                    )
                    .await?]),
            )
            .await?;
        } else {
            t = call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?;
        }
        world
            .set(
                &this,
                "rolloverAt",
                world
                    .call(&this, "computeRollover", Args::new([t.clone()]))
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:TimedRotatingFileHandler.computeRollover`
fn timed_rotating_file_handler_compute_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let currenttime = locals.take("currentTime");
        let mut result = op(
            world,
            Op::Add,
            &currenttime,
            &world.get(&this, "interval").await?,
        )
        .await?;
        if (equal(world, &world.get(&this, "when").await?, &text("MIDNIGHT")).await?)
            || world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "when").await?,
                            "startswith",
                            Args::new([text("W")]),
                        )
                        .await?,
                )
                .await?
        {
            let mut t = Val::None;
            if world.is_true(&world.get(&this, "utc").await?).await? {
                t = call(world, "time:gmtime", Args::new([currenttime.clone()])).await?;
            } else {
                t = call(world, "time:localtime", Args::new([currenttime.clone()])).await?;
            }
            let currenthour = item(world, &t, &Val::Int(3)).await?;
            let currentminute = item(world, &t, &Val::Int(4)).await?;
            let currentsecond = item(world, &t, &Val::Int(5)).await?;
            let mut currentday = item(world, &t, &Val::Int(6)).await?;
            let mut rotate_ts = Val::None;
            if world.get(&this, "atTime").await?.is_none() {
                rotate_ts = world.look_up("logging.handlers:_MIDNIGHT").await?;
            } else {
                rotate_ts = op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Mul,
                        &op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Mul,
                                &world.get(&this, "atTime.hour").await?,
                                &Val::Int(60),
                            )
                            .await?,
                            &world.get(&this, "atTime.minute").await?,
                        )
                        .await?,
                        &Val::Int(60),
                    )
                    .await?,
                    &world.get(&this, "atTime.second").await?,
                )
                .await?;
            }
            let mut r = op(
                world,
                Op::Sub,
                &rotate_ts,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Mul,
                        &op(
                            world,
                            Op::Add,
                            &op(world, Op::Mul, &currenthour, &Val::Int(60)).await?,
                            &currentminute,
                        )
                        .await?,
                        &Val::Int(60),
                    )
                    .await?,
                    &currentsecond,
                )
                .await?,
            )
            .await?;
            if ordered(world, &r, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                r = change(
                    world,
                    Op::Add,
                    &r,
                    &world.look_up("logging.handlers:_MIDNIGHT").await?,
                )
                .await?;
                currentday = op(
                    world,
                    Op::Mod,
                    &op(world, Op::Add, &currentday, &Val::Int(1)).await?,
                    &Val::Int(7),
                )
                .await?;
            }
            result = op(world, Op::Add, &currenttime, &r).await?;
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "when").await?,
                            "startswith",
                            Args::new([text("W")]),
                        )
                        .await?,
                )
                .await?
            {
                let day = currentday.clone();
                if !equal(world, &day, &world.get(&this, "dayOfWeek").await?).await? {
                    let mut daystowait = Val::None;
                    if ordered(
                        world,
                        &day,
                        &world.get(&this, "dayOfWeek").await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        daystowait =
                            op(world, Op::Sub, &world.get(&this, "dayOfWeek").await?, &day).await?;
                    } else {
                        daystowait = op(
                            world,
                            Op::Add,
                            &op(
                                world,
                                Op::Add,
                                &op(world, Op::Sub, &Val::Int(6), &day).await?,
                                &world.get(&this, "dayOfWeek").await?,
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?;
                    }
                    result = change(
                        world,
                        Op::Add,
                        &result,
                        &op(
                            world,
                            Op::Mul,
                            &daystowait,
                            &world.look_up("logging.handlers:_MIDNIGHT").await?,
                        )
                        .await?,
                    )
                    .await?;
                }
                result = change(
                    world,
                    Op::Add,
                    &result,
                    &op(
                        world,
                        Op::Sub,
                        &world.get(&this, "interval").await?,
                        &op(
                            world,
                            Op::Mul,
                            &world.look_up("logging.handlers:_MIDNIGHT").await?,
                            &Val::Int(7),
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
            } else {
                result = change(
                    world,
                    Op::Add,
                    &result,
                    &op(
                        world,
                        Op::Sub,
                        &world.get(&this, "interval").await?,
                        &world.look_up("logging.handlers:_MIDNIGHT").await?,
                    )
                    .await?,
                )
                .await?;
            }
            if !(world.is_true(&world.get(&this, "utc").await?).await?) {
                let dstnow = item(world, &t, &Val::Int(-1)).await?;
                let dstatrollover = item(
                    world,
                    &call(world, "time:localtime", Args::new([result.clone()])).await?,
                    &Val::Int(-1),
                )
                .await?;
                if !equal(world, &dstnow, &dstatrollover).await? {
                    let mut addend = Val::None;
                    if !world.is_true(&dstnow).await? {
                        addend = Val::Int(-3600);
                        if !(world
                            .is_true(
                                &item(
                                    world,
                                    &call(
                                        world,
                                        "time:localtime",
                                        Args::new([
                                            op(world, Op::Sub, &result, &Val::Int(3600)).await?
                                        ]),
                                    )
                                    .await?,
                                    &Val::Int(-1),
                                )
                                .await?,
                            )
                            .await?)
                        {
                            addend = Val::Int(0);
                        }
                    } else {
                        addend = Val::Int(3600);
                    }
                    result = change(world, Op::Add, &result, &addend).await?;
                }
            }
        }
        Ok(result.clone())
    })
}

/// `logging.handlers:TimedRotatingFileHandler.shouldRollover`
fn timed_rotating_file_handler_should_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let t = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        if ordered(
            world,
            &t,
            &world.get(&this, "rolloverAt").await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "posixpath:exists",
                        Args::new([world.get(&this, "baseFilename").await?]),
                    )
                    .await?,
                )
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "posixpath:isfile",
                            Args::new([world.get(&this, "baseFilename").await?]),
                        )
                        .await?,
                    )
                    .await?)
            {
                world
                    .set(
                        &this,
                        "rolloverAt",
                        world
                            .call(&this, "computeRollover", Args::new([t.clone()]))
                            .await?,
                    )
                    .await?;
                return Ok(Val::Bool(false));
            }
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `logging.handlers:TimedRotatingFileHandler.getFilesToDelete`
fn timed_rotating_file_handler_get_files_to_delete(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "posixpath:split",
                Args::new([world.get(&this, "baseFilename").await?]),
            )
            .await?,
        )
        .await?;
        let dirname = part_1;
        let basename = part_2;
        let filenames = call(world, "os:listdir", Args::new([dirname.clone()])).await?;
        let mut result = list(vec![]);
        if world.get(&this, "namer").await?.is_none() {
            let prefix = op(world, Op::Add, &basename, &text(".")).await?;
            let plen = call(world, "builtins:len", Args::new([prefix.clone()])).await?;
            let mut suffix = Val::None;
            let mut each_3 = Each::of(world, &filenames).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let filename = thing_4;
                if equal(
                    world,
                    &item(
                        world,
                        &filename,
                        &slice(world, Val::None, plen.clone(), Val::None).await?,
                    )
                    .await?,
                    &prefix,
                )
                .await?
                {
                    suffix = item(
                        world,
                        &filename,
                        &slice(world, plen.clone(), Val::None, Val::None).await?,
                    )
                    .await?;
                    if world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&this, "extMatch").await?,
                                    "fullmatch",
                                    Args::new([suffix.clone()]),
                                )
                                .await?,
                        )
                        .await?
                    {
                        world
                            .call(
                                &result,
                                "append",
                                Args::new([call(
                                    world,
                                    "posixpath:join",
                                    Args::new([dirname.clone(), filename.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                    }
                }
            }
        } else {
            let mut dfn = Val::None;
            let mut each_5 = Each::of(world, &filenames).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let filename = thing_6;
                let mut m = world
                    .call(
                        &world.get(&this, "extMatch").await?,
                        "search",
                        Args::new([filename.clone()]),
                    )
                    .await?;
                while world.is_true(&m).await? {
                    dfn = world
                        .call(
                            &this,
                            "namer",
                            Args::new([op(
                                world,
                                Op::Add,
                                &op(
                                    world,
                                    Op::Add,
                                    &world.get(&this, "baseFilename").await?,
                                    &text("."),
                                )
                                .await?,
                                &item(world, &m, &Val::Int(0)).await?,
                            )
                            .await?]),
                        )
                        .await?;
                    if equal(
                        world,
                        &call(world, "posixpath:basename", Args::new([dfn.clone()])).await?,
                        &filename,
                    )
                    .await?
                    {
                        world
                            .call(
                                &result,
                                "append",
                                Args::new([call(
                                    world,
                                    "posixpath:join",
                                    Args::new([dirname.clone(), filename.clone()]),
                                )
                                .await?]),
                            )
                            .await?;
                        break;
                    }
                    m = world
                        .call(
                            &world.get(&this, "extMatch").await?,
                            "search",
                            Args::new([
                                filename.clone(),
                                op(
                                    world,
                                    Op::Add,
                                    &world.call(&m, "start", Args::default()).await?,
                                    &Val::Int(1),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                }
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([result.clone()])).await?,
            &world.get(&this, "backupCount").await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            result = list(vec![]);
        } else {
            world.call(&result, "sort", Args::default()).await?;
            result = item(
                world,
                &result,
                &slice(
                    world,
                    Val::None,
                    op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([result.clone()])).await?,
                        &world.get(&this, "backupCount").await?,
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `logging.handlers:TimedRotatingFileHandler.doRollover`
fn timed_rotating_file_handler_do_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let currenttime = call(
            world,
            "builtins:int",
            Args::new([call(world, "time:time", Args::default()).await?]),
        )
        .await?;
        let t = op(
            world,
            Op::Sub,
            &world.get(&this, "rolloverAt").await?,
            &world.get(&this, "interval").await?,
        )
        .await?;
        let mut timetuple = Val::None;
        if world.is_true(&world.get(&this, "utc").await?).await? {
            timetuple = call(world, "time:gmtime", Args::new([t.clone()])).await?;
        } else {
            timetuple = call(world, "time:localtime", Args::new([t.clone()])).await?;
            let dstnow = item(
                world,
                &call(world, "time:localtime", Args::new([currenttime.clone()])).await?,
                &Val::Int(-1),
            )
            .await?;
            let dstthen = item(world, &timetuple, &Val::Int(-1)).await?;
            if !equal(world, &dstnow, &dstthen).await? {
                let mut addend = Val::None;
                if world.is_true(&dstnow).await? {
                    addend = Val::Int(3600);
                } else {
                    addend = Val::Int(-3600);
                }
                timetuple = call(
                    world,
                    "time:localtime",
                    Args::new([op(world, Op::Add, &t, &addend).await?]),
                )
                .await?;
            }
        }
        let dfn = world
            .call(
                &this,
                "rotation_filename",
                Args::new([op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &world.get(&this, "baseFilename").await?,
                        &text("."),
                    )
                    .await?,
                    &call(
                        world,
                        "time:strftime",
                        Args::new([world.get(&this, "suffix").await?, timetuple.clone()]),
                    )
                    .await?,
                )
                .await?]),
            )
            .await?;
        if world
            .is_true(&call(world, "posixpath:exists", Args::new([dfn.clone()])).await?)
            .await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&world.get(&this, "stream").await?).await? {
            world
                .call(&world.get(&this, "stream").await?, "close", Args::default())
                .await?;
            world.set(&this, "stream", Val::None).await?;
        }
        world
            .call(
                &this,
                "rotate",
                Args::new([world.get(&this, "baseFilename").await?, dfn.clone()]),
            )
            .await?;
        if ordered(
            world,
            &world.get(&this, "backupCount").await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let mut each_1 = Each::of(
                world,
                &world
                    .call(&this, "getFilesToDelete", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let s = thing_2;
                call(world, "os:remove", Args::new([s.clone()])).await?;
            }
        }
        if !(world.is_true(&world.get(&this, "delay").await?).await?) {
            world
                .set(
                    &this,
                    "stream",
                    world.call(&this, "_open", Args::default()).await?,
                )
                .await?;
        }
        world
            .set(
                &this,
                "rolloverAt",
                world
                    .call(&this, "computeRollover", Args::new([currenttime.clone()]))
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:WatchedFileHandler.__init__`
fn watched_file_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let filename = locals.take("filename");
        let mode = locals.take("mode");
        let mut encoding = locals.take("encoding");
        let delay = locals.take("delay");
        let errors = locals.take("errors");
        if !contains(world, &mode, &text("b")).await? {
            encoding = call(world, "io:text_encoding", Args::new([encoding.clone()])).await?;
        }
        call(
            world,
            "logging:FileHandler.__init__",
            Args::new([this.clone(), filename.clone()])
                .with("mode", mode.clone())
                .with("encoding", encoding.clone())
                .with("delay", delay.clone())
                .with("errors", errors.clone()),
        )
        .await?;
        let [part_1, part_2] = unpack(world, &Val::tuple([Val::Int(-1), Val::Int(-1)])).await?;
        world.set(&this, "dev", part_1).await?;
        world.set(&this, "ino", part_2).await?;
        world.call(&this, "_statstream", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:WatchedFileHandler._statstream`
fn watched_file_handler_statstream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "stream").await?.is_none() {
            return Ok(Val::None);
        }
        let sres = call(
            world,
            "os:fstat",
            Args::new([world
                .call(
                    &world.get(&this, "stream").await?,
                    "fileno",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        world
            .set(&this, "dev", world.get(&sres, "st_dev").await?)
            .await?;
        world
            .set(&this, "ino", world.get(&sres, "st_ino").await?)
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:WatchedFileHandler.reopenIfNeeded`
fn watched_file_handler_reopen_if_needed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.get(&this, "stream").await?.is_none() {
            return Ok(Val::None);
        }
        let mut reopen = Val::None;
        let mut done_1 = block(async {
            let sres = call(
                world,
                "os:stat",
                Args::new([world.get(&this, "baseFilename").await?]),
            )
            .await?;
            reopen = Val::Bool(
                (!equal(
                    world,
                    &world.get(&sres, "st_dev").await?,
                    &world.get(&this, "dev").await?,
                )
                .await?)
                    || (!equal(
                        world,
                        &world.get(&sres, "st_ino").await?,
                        &world.get(&this, "ino").await?,
                    )
                    .await?),
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    reopen = Val::Bool(true);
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
        if !world.is_true(&reopen).await? {
            return Ok(Val::None);
        }
        world
            .call(&world.get(&this, "stream").await?, "flush", Args::default())
            .await?;
        world
            .call(&world.get(&this, "stream").await?, "close", Args::default())
            .await?;
        world.set(&this, "stream", Val::None).await?;
        world
            .set(
                &this,
                "stream",
                world.call(&this, "_open", Args::default()).await?,
            )
            .await?;
        world.call(&this, "_statstream", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:WatchedFileHandler.emit`
fn watched_file_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world.call(&this, "reopenIfNeeded", Args::default()).await?;
        call(
            world,
            "logging:FileHandler.emit",
            Args::new([this.clone(), record.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:SocketHandler.__init__`
fn socket_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let port = locals.take("port");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        world.set(&this, "host", host.clone()).await?;
        world.set(&this, "port", port.clone()).await?;
        if port.is_none() {
            world.set(&this, "address", host.clone()).await?;
        } else {
            world
                .set(&this, "address", Val::tuple([host.clone(), port.clone()]))
                .await?;
        }
        world.set(&this, "sock", Val::None).await?;
        world.set(&this, "closeOnError", Val::Bool(false)).await?;
        world.set(&this, "retryTime", Val::None).await?;
        world.set(&this, "retryStart", Val::Float(1.0)).await?;
        world.set(&this, "retryMax", Val::Float(30.0)).await?;
        world.set(&this, "retryFactor", Val::Float(2.0)).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:SocketHandler.makeSocket`
fn socket_handler_make_socket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        let mut result = Val::None;
        if !world.get(&this, "port").await?.is_none() {
            result = call(
                world,
                "socket:create_connection",
                Args::new([world.get(&this, "address").await?]).with("timeout", timeout.clone()),
            )
            .await?;
        } else {
            result = call(
                world,
                "socket:socket",
                Args::new([
                    world.look_up("socket:AF_UNIX").await?,
                    world.look_up("socket:SOCK_STREAM").await?,
                ]),
            )
            .await?;
            world
                .call(&result, "settimeout", Args::new([timeout.clone()]))
                .await?;
            let mut done_1 = block(async {
                world
                    .call(
                        &result,
                        "connect",
                        Args::new([world.get(&this, "address").await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        world.call(&result, "close", Args::default()).await?;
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
        }
        Ok(result.clone())
    })
}

/// `logging.handlers:SocketHandler.createSocket`
fn socket_handler_create_socket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = call(world, "time:time", Args::default()).await?;
        let mut attempt = Val::None;
        if world.get(&this, "retryTime").await?.is_none() {
            attempt = Val::Bool(true);
        } else {
            attempt = Val::Bool(
                ordered(
                    world,
                    &now,
                    &world.get(&this, "retryTime").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?,
            );
        }
        if world.is_true(&attempt).await? {
            let mut done_1 = block(async {
                world
                    .set(
                        &this,
                        "sock",
                        world.call(&this, "makeSocket", Args::default()).await?,
                    )
                    .await?;
                world.set(&this, "retryTime", Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        if world.get(&this, "retryTime").await?.is_none() {
                            world
                                .set(&this, "retryPeriod", world.get(&this, "retryStart").await?)
                                .await?;
                        } else {
                            world
                                .set(
                                    &this,
                                    "retryPeriod",
                                    op(
                                        world,
                                        Op::Mul,
                                        &world.get(&this, "retryPeriod").await?,
                                        &world.get(&this, "retryFactor").await?,
                                    )
                                    .await?,
                                )
                                .await?;
                            if ordered(
                                world,
                                &world.get(&this, "retryPeriod").await?,
                                &world.get(&this, "retryMax").await?,
                                std::cmp::Ordering::is_gt,
                            )
                            .await?
                            {
                                world
                                    .set(&this, "retryPeriod", world.get(&this, "retryMax").await?)
                                    .await?;
                            }
                        }
                        world
                            .set(
                                &this,
                                "retryTime",
                                op(
                                    world,
                                    Op::Add,
                                    &now,
                                    &world.get(&this, "retryPeriod").await?,
                                )
                                .await?,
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
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:SocketHandler.send`
fn socket_handler_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let s = locals.take("s");
        if world.get(&this, "sock").await?.is_none() {
            world.call(&this, "createSocket", Args::default()).await?;
        }
        if world.is_true(&world.get(&this, "sock").await?).await? {
            let mut done_1 = block(async {
                world
                    .call(
                        &world.get(&this, "sock").await?,
                        "sendall",
                        Args::new([s.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        world
                            .call(&world.get(&this, "sock").await?, "close", Args::default())
                            .await?;
                        world.set(&this, "sock", Val::None).await?;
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
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:SocketHandler.makePickle`
fn socket_handler_make_pickle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let ei = world.get(&record, "exc_info").await?;
        if world.is_true(&ei).await? {
            let _dummy = world
                .call(&this, "format", Args::new([record.clone()]))
                .await?;
        }
        let d = call(
            world,
            "builtins:dict",
            Args::new([world.get(&record, "__dict__").await?]),
        )
        .await?;
        put_item(
            world,
            &d,
            &text("msg"),
            world.call(&record, "getMessage", Args::default()).await?,
        )
        .await?;
        put_item(world, &d, &text("args"), Val::None).await?;
        put_item(world, &d, &text("exc_info"), Val::None).await?;
        world
            .call(&d, "pop", Args::new([text("message"), Val::None]))
            .await?;
        let s = call(world, "pickle:dumps", Args::new([d.clone(), Val::Int(1)])).await?;
        let slen = call(
            world,
            "struct:pack",
            Args::new([
                text(">L"),
                call(world, "builtins:len", Args::new([s.clone()])).await?,
            ]),
        )
        .await?;
        op(world, Op::Add, &slen, &s).await
    })
}

/// `logging.handlers:SocketHandler.handleError`
fn socket_handler_handle_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        if world
            .is_true(&world.get(&this, "closeOnError").await?)
            .await?
            && world.is_true(&world.get(&this, "sock").await?).await?
        {
            world
                .call(&world.get(&this, "sock").await?, "close", Args::default())
                .await?;
            world.set(&this, "sock", Val::None).await?;
        } else {
            call(
                world,
                "logging:Handler.handleError",
                Args::new([this.clone(), record.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:SocketHandler.emit`
fn socket_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let s = world
                .call(&this, "makePickle", Args::new([record.clone()]))
                .await?;
            world.call(&this, "send", Args::new([s.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `logging.handlers:SocketHandler.close`
fn socket_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let sock = world.get(&this, "sock").await?;
            if world.is_true(&sock).await? {
                world.set(&this, "sock", Val::None).await?;
                world.call(&sock, "close", Args::default()).await?;
            }
            call(world, "logging:Handler.close", Args::new([this.clone()])).await?;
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

/// `logging.handlers:DatagramHandler.__init__`
fn datagram_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let port = locals.take("port");
        world
            .call(
                &world.look_up("logging.handlers:SocketHandler").await?,
                "__init__",
                Args::new([this.clone(), host.clone(), port.clone()]),
            )
            .await?;
        world.set(&this, "closeOnError", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:DatagramHandler.makeSocket`
fn datagram_handler_make_socket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut family = Val::None;
        if world.get(&this, "port").await?.is_none() {
            family = world.look_up("socket:AF_UNIX").await?;
        } else {
            family = world.look_up("socket:AF_INET").await?;
        }
        let s = call(
            world,
            "socket:socket",
            Args::new([family.clone(), world.look_up("socket:SOCK_DGRAM").await?]),
        )
        .await?;
        Ok(s.clone())
    })
}

/// `logging.handlers:DatagramHandler.send`
fn datagram_handler_send(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let s = locals.take("s");
        if world.get(&this, "sock").await?.is_none() {
            world.call(&this, "createSocket", Args::default()).await?;
        }
        world
            .call(
                &world.get(&this, "sock").await?,
                "sendto",
                Args::new([s.clone(), world.get(&this, "address").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:SysLogHandler.__init__`
fn sys_log_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let address = locals.take("address");
        let facility = locals.take("facility");
        let socktype = locals.take("socktype");
        let timeout = locals.take("timeout");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        world.set(&this, "address", address.clone()).await?;
        world.set(&this, "facility", facility.clone()).await?;
        world.set(&this, "socktype", socktype.clone()).await?;
        world.set(&this, "timeout", timeout.clone()).await?;
        world.set(&this, "socket", Val::None).await?;
        world.call(&this, "createSocket", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:SysLogHandler._connect_unixsocket`
fn sys_log_handler_connect_unixsocket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let address = locals.take("address");
        let mut use_socktype = world.get(&this, "socktype").await?;
        if use_socktype.is_none() {
            use_socktype = world.look_up("socket:SOCK_DGRAM").await?;
        }
        world
            .set(
                &this,
                "socket",
                call(
                    world,
                    "socket:socket",
                    Args::new([world.look_up("socket:AF_UNIX").await?, use_socktype.clone()]),
                )
                .await?,
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&this, "socket").await?,
                    "connect",
                    Args::new([address.clone()]),
                )
                .await?;
            world.set(&this, "socktype", use_socktype.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    world
                        .call(&world.get(&this, "socket").await?, "close", Args::default())
                        .await?;
                    if !world.get(&this, "socktype").await?.is_none() {
                        return Err(error_2.clone());
                    }
                    use_socktype = world.look_up("socket:SOCK_STREAM").await?;
                    world
                        .set(
                            &this,
                            "socket",
                            call(
                                world,
                                "socket:socket",
                                Args::new([
                                    world.look_up("socket:AF_UNIX").await?,
                                    use_socktype.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?;
                    let mut done_3 = block(async {
                        world
                            .call(
                                &world.get(&this, "socket").await?,
                                "connect",
                                Args::new([address.clone()]),
                            )
                            .await?;
                        world.set(&this, "socktype", use_socktype.clone()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_4) = &done_3 {
                        let error_4 = error_4.clone();
                        if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                            done_3 = block(async {
                                world
                                    .call(
                                        &world.get(&this, "socket").await?,
                                        "close",
                                        Args::default(),
                                    )
                                    .await?;
                                return Err(error_4.clone());
                            })
                            .await;
                        }
                    }
                    match done_3? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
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

/// `logging.handlers:SysLogHandler.createSocket`
fn sys_log_handler_create_socket(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let address = world.get(&this, "address").await?;
        let mut socktype = world.get(&this, "socktype").await?;
        if world
            .is_instance(&address, &world.name("builtins:str")?)
            .await?
        {
            world.set(&this, "unixsocket", Val::Bool(true)).await?;
            let mut done_1 = block(async {
                world
                    .call(&this, "_connect_unixsocket", Args::new([address.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            world.set(&this, "unixsocket", Val::Bool(false)).await?;
            if socktype.is_none() {
                socktype = world.look_up("socket:SOCK_DGRAM").await?;
            }
            let [part_3, part_4] = unpack(world, &address).await?;
            let host = part_3;
            let port = part_4;
            let ress = call(
                world,
                "socket:getaddrinfo",
                Args::new([host.clone(), port.clone(), Val::Int(0), socktype.clone()]),
            )
            .await?;
            if !world.is_true(&ress).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([text("getaddrinfo returns an empty list")]),
                    )
                    .await?,
                )
                .await);
            }
            let mut err = Val::None;
            let mut sock = Val::None;
            let mut exc = Val::None;
            let mut each_5 = Each::of(world, &ress).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let res = thing_6;
                let [part_7, part_8, part_9, part_10, part_11] = unpack(world, &res).await?;
                let af = part_7;
                socktype = part_8;
                let proto = part_9;
                let _unused = part_10;
                let sa = part_11;
                let value_12 = Val::None;
                err = value_12.clone();
                sock = value_12.clone();
                let mut done_13 = block(async {
                    sock = call(
                        world,
                        "socket:socket",
                        Args::new([af.clone(), socktype.clone(), proto.clone()]),
                    )
                    .await?;
                    if world.is_true(&world.get(&this, "timeout").await?).await? {
                        world
                            .call(
                                &sock,
                                "settimeout",
                                Args::new([world.get(&this, "timeout").await?]),
                            )
                            .await?;
                    }
                    if equal(
                        world,
                        &socktype,
                        &world.look_up("socket:SOCK_STREAM").await?,
                    )
                    .await?
                    {
                        world
                            .call(&sock, "connect", Args::new([sa.clone()]))
                            .await?;
                    }
                    return Ok(Flow::Break);
                })
                .await;
                if let Err(error_14) = &done_13 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_14.clone());
                        done_13 = block(async {
                            err = exc.clone();
                            if !sock.is_none() {
                                world.call(&sock, "close", Args::default()).await?;
                            }
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_13? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            if !err.is_none() {
                return Err(raised(world, &err).await);
            }
            world.set(&this, "socket", sock.clone()).await?;
            world.set(&this, "socktype", socktype.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:SysLogHandler.encodePriority`
fn sys_log_handler_encode_priority(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut facility = locals.take("facility");
        let mut priority = locals.take("priority");
        if world
            .is_instance(&facility, &world.name("builtins:str")?)
            .await?
        {
            facility = item(world, &world.get(&this, "facility_names").await?, &facility).await?;
        }
        if world
            .is_instance(&priority, &world.name("builtins:str")?)
            .await?
        {
            priority = item(world, &world.get(&this, "priority_names").await?, &priority).await?;
        }
        op(
            world,
            Op::Or,
            &op(world, Op::Left, &facility, &Val::Int(3)).await?,
            &priority,
        )
        .await
    })
}

/// `logging.handlers:SysLogHandler.close`
fn sys_log_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let sock = world.get(&this, "socket").await?;
            if world.is_true(&sock).await? {
                world.set(&this, "socket", Val::None).await?;
                world.call(&sock, "close", Args::default()).await?;
            }
            call(world, "logging:Handler.close", Args::new([this.clone()])).await?;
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

/// `logging.handlers:SysLogHandler.mapPriority`
fn sys_log_handler_map_priority(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let levelname = locals.take("levelName");
        world
            .call(
                &world.get(&this, "priority_map").await?,
                "get",
                Args::new([levelname.clone(), text("warning")]),
            )
            .await
    })
}

/// `logging.handlers:SysLogHandler.emit`
fn sys_log_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let mut msg = world
                .call(&this, "format", Args::new([record.clone()]))
                .await?;
            if world.is_true(&world.get(&this, "ident").await?).await? {
                msg = op(world, Op::Add, &world.get(&this, "ident").await?, &msg).await?;
            }
            if world
                .is_true(&world.get(&this, "append_nul").await?)
                .await?
            {
                msg = change(world, Op::Add, &msg, &text("\u{0}")).await?;
            }
            let mut prio = op(
                world,
                Op::Mod,
                &text("<%d>"),
                &world
                    .call(
                        &this,
                        "encodePriority",
                        Args::new([
                            world.get(&this, "facility").await?,
                            world
                                .call(
                                    &this,
                                    "mapPriority",
                                    Args::new([world.get(&record, "levelname").await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
            )
            .await?;
            prio = world
                .call(&prio, "encode", Args::new([text("utf-8")]))
                .await?;
            msg = world
                .call(&msg, "encode", Args::new([text("utf-8")]))
                .await?;
            msg = op(world, Op::Add, &prio, &msg).await?;
            if !(world.is_true(&world.get(&this, "socket").await?).await?) {
                world.call(&this, "createSocket", Args::default()).await?;
            }
            if world
                .is_true(&world.get(&this, "unixsocket").await?)
                .await?
            {
                let mut done_2 = block(async {
                    world
                        .call(
                            &world.get(&this, "socket").await?,
                            "send",
                            Args::new([msg.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_3) = &done_2 {
                    let error_3 = error_3.clone();
                    if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                        done_2 = block(async {
                            world
                                .call(&world.get(&this, "socket").await?, "close", Args::default())
                                .await?;
                            world
                                .call(
                                    &this,
                                    "_connect_unixsocket",
                                    Args::new([world.get(&this, "address").await?]),
                                )
                                .await?;
                            world
                                .call(
                                    &world.get(&this, "socket").await?,
                                    "send",
                                    Args::new([msg.clone()]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_2? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            } else if equal(
                world,
                &world.get(&this, "socktype").await?,
                &world.look_up("socket:SOCK_DGRAM").await?,
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "socket").await?,
                        "sendto",
                        Args::new([msg.clone(), world.get(&this, "address").await?]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &world.get(&this, "socket").await?,
                        "sendall",
                        Args::new([msg.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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

/// `logging.handlers:SMTPHandler.__init__`
fn smtphandler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mailhost = locals.take("mailhost");
        let fromaddr = locals.take("fromaddr");
        let mut toaddrs = locals.take("toaddrs");
        let subject = locals.take("subject");
        let credentials = locals.take("credentials");
        let secure = locals.take("secure");
        let timeout = locals.take("timeout");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        if world
            .is_instance(
                &mailhost,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            let [part_1, part_2] = unpack(world, &mailhost).await?;
            world.set(&this, "mailhost", part_1).await?;
            world.set(&this, "mailport", part_2).await?;
        } else {
            let [part_3, part_4] =
                unpack(world, &Val::tuple([mailhost.clone(), Val::None])).await?;
            world.set(&this, "mailhost", part_3).await?;
            world.set(&this, "mailport", part_4).await?;
        }
        if world
            .is_instance(
                &credentials,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            let [part_5, part_6] = unpack(world, &credentials).await?;
            world.set(&this, "username", part_5).await?;
            world.set(&this, "password", part_6).await?;
        } else {
            world.set(&this, "username", Val::None).await?;
        }
        world.set(&this, "fromaddr", fromaddr.clone()).await?;
        if world
            .is_instance(&toaddrs, &world.name("builtins:str")?)
            .await?
        {
            toaddrs = list(vec![toaddrs.clone()]);
        }
        world.set(&this, "toaddrs", toaddrs.clone()).await?;
        world.set(&this, "subject", subject.clone()).await?;
        world.set(&this, "secure", secure.clone()).await?;
        world.set(&this, "timeout", timeout.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:SMTPHandler.getSubject`
fn smtphandler_get_subject(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "subject").await
    })
}

/// `logging.handlers:SMTPHandler.emit`
fn smtphandler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let smtplib = world.look_up("smtplib").await?;
            let emailmessage = world.look_up("email.message:EmailMessage").await?;
            let email = world.look_up("email").await?;
            let mut port = world.get(&this, "mailport").await?;
            if !world.is_true(&port).await? {
                port = world.get(&smtplib, "SMTP_PORT").await?;
            }
            let smtp = world
                .call(
                    &smtplib,
                    "SMTP",
                    Args::new([world.get(&this, "mailhost").await?, port.clone()])
                        .with("timeout", world.get(&this, "timeout").await?),
                )
                .await?;
            let msg = world
                .call(&emailmessage, "__call__", Args::default())
                .await?;
            put_item(
                world,
                &msg,
                &text("From"),
                world.get(&this, "fromaddr").await?,
            )
            .await?;
            put_item(
                world,
                &msg,
                &text("To"),
                world
                    .call(
                        &text(","),
                        "join",
                        Args::new([world.get(&this, "toaddrs").await?]),
                    )
                    .await?,
            )
            .await?;
            put_item(
                world,
                &msg,
                &text("Subject"),
                world
                    .call(&this, "getSubject", Args::new([record.clone()]))
                    .await?,
            )
            .await?;
            put_item(
                world,
                &msg,
                &text("Date"),
                world
                    .call(
                        &world.get(&email, "utils").await?,
                        "localtime",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            world
                .call(
                    &msg,
                    "set_content",
                    Args::new([world
                        .call(&this, "format", Args::new([record.clone()]))
                        .await?]),
                )
                .await?;
            if world.is_true(&world.get(&this, "username").await?).await? {
                if !world.get(&this, "secure").await?.is_none() {
                    let ssl = world.look_up("ssl").await?;
                    let mut keyfile = Val::None;
                    let mut done_2 = block(async {
                        keyfile =
                            item(world, &world.get(&this, "secure").await?, &Val::Int(0)).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_3) = &done_2 {
                        let error_3 = error_3.clone();
                        if takes(world, &error_3, &world.name("builtins:IndexError")?).await? {
                            done_2 = block(async {
                                keyfile = Val::None;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_2? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    let mut certfile = Val::None;
                    let mut done_4 = block(async {
                        certfile =
                            item(world, &world.get(&this, "secure").await?, &Val::Int(1)).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_5) = &done_4 {
                        let error_5 = error_5.clone();
                        if takes(world, &error_5, &world.name("builtins:IndexError")?).await? {
                            done_4 = block(async {
                                certfile = Val::None;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_4? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    let context = world
                        .call(
                            &ssl,
                            "_create_stdlib_context",
                            Args::default()
                                .with("certfile", certfile.clone())
                                .with("keyfile", keyfile.clone()),
                        )
                        .await?;
                    world.call(&smtp, "ehlo", Args::default()).await?;
                    world
                        .call(
                            &smtp,
                            "starttls",
                            Args::default().with("context", context.clone()),
                        )
                        .await?;
                    world.call(&smtp, "ehlo", Args::default()).await?;
                }
                world
                    .call(
                        &smtp,
                        "login",
                        Args::new([
                            world.get(&this, "username").await?,
                            world.get(&this, "password").await?,
                        ]),
                    )
                    .await?;
            }
            world
                .call(&smtp, "send_message", Args::new([msg.clone()]))
                .await?;
            world.call(&smtp, "quit", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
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

/// `logging.handlers:NTEventLogHandler.__init__`
fn ntevent_log_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let appname = locals.take("appname");
        let mut dllname = locals.take("dllname");
        let logtype = locals.take("logtype");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        let mut done_1 = block(async {
            let win32evtlogutil = world.look_up("win32evtlogutil").await?;
            let win32evtlog = world.look_up("win32evtlog").await?;
            world.set(&this, "appname", appname.clone()).await?;
            world.set(&this, "_welu", win32evtlogutil.clone()).await?;
            if !world.is_true(&dllname).await? {
                dllname = call(
                    world,
                    "posixpath:split",
                    Args::new([world.get(&this, "_welu.__file__").await?]),
                )
                .await?;
                dllname = call(
                    world,
                    "posixpath:split",
                    Args::new([item(world, &dllname, &Val::Int(0)).await?]),
                )
                .await?;
                dllname = call(
                    world,
                    "posixpath:join",
                    Args::new([
                        item(world, &dllname, &Val::Int(0)).await?,
                        text("win32service.pyd"),
                    ]),
                )
                .await?;
            }
            world.set(&this, "dllname", dllname.clone()).await?;
            world.set(&this, "logtype", logtype.clone()).await?;
            let mut done_2 = block(async {
                world
                    .call(
                        &world.get(&this, "_welu").await?,
                        "AddSourceToRegistry",
                        Args::new([appname.clone(), dllname.clone(), logtype.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    let e = Val::from(error_3.clone());
                    done_2 = block(async {
                        if !equal(
                            world,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([e.clone(), text("winerror"), Val::None]),
                            )
                            .await?,
                            &Val::Int(5),
                        )
                        .await?
                        {
                            return Err(error_3.clone());
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            world
                .set(
                    &this,
                    "deftype",
                    world.get(&win32evtlog, "EVENTLOG_ERROR_TYPE").await?,
                )
                .await?;
            world
                .set(&this, "typemap", {
                    let new_4 = NewDict::default();
                    new_4.put(
                        world.look_up("logging:DEBUG").await?,
                        world.get(&win32evtlog, "EVENTLOG_INFORMATION_TYPE").await?,
                    );
                    new_4.put(
                        world.look_up("logging:INFO").await?,
                        world.get(&win32evtlog, "EVENTLOG_INFORMATION_TYPE").await?,
                    );
                    new_4.put(
                        world.look_up("logging:WARNING").await?,
                        world.get(&win32evtlog, "EVENTLOG_WARNING_TYPE").await?,
                    );
                    new_4.put(
                        world.look_up("logging:ERROR").await?,
                        world.get(&win32evtlog, "EVENTLOG_ERROR_TYPE").await?,
                    );
                    new_4.put(
                        world.look_up("logging:CRITICAL").await?,
                        world.get(&win32evtlog, "EVENTLOG_ERROR_TYPE").await?,
                    );
                    new_4.done()
                })
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
call(world, "builtins:print", Args::new([text("The Python Win32 extensions for NT (service, event logging) appear not to be available.")])).await?;
world.set(&this, "_welu", Val::None).await?;
Ok(Flow::Next)
}).await;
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

/// `logging.handlers:NTEventLogHandler.getMessageID`
fn ntevent_log_handler_get_message_id(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Int(1)) })
}

/// `logging.handlers:NTEventLogHandler.getEventCategory`
fn ntevent_log_handler_get_event_category(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Int(0)) })
}

/// `logging.handlers:NTEventLogHandler.getEventType`
fn ntevent_log_handler_get_event_type(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .call(
                &world.get(&this, "typemap").await?,
                "get",
                Args::new([
                    world.get(&record, "levelno").await?,
                    world.get(&this, "deftype").await?,
                ]),
            )
            .await
    })
}

/// `logging.handlers:NTEventLogHandler.emit`
fn ntevent_log_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        if world.is_true(&world.get(&this, "_welu").await?).await? {
            let mut done_1 = block(async {
                let id = world
                    .call(&this, "getMessageID", Args::new([record.clone()]))
                    .await?;
                let cat = world
                    .call(&this, "getEventCategory", Args::new([record.clone()]))
                    .await?;
                let type_ = world
                    .call(&this, "getEventType", Args::new([record.clone()]))
                    .await?;
                let msg = world
                    .call(&this, "format", Args::new([record.clone()]))
                    .await?;
                world
                    .call(
                        &world.get(&this, "_welu").await?,
                        "ReportEvent",
                        Args::new([
                            world.get(&this, "appname").await?,
                            id.clone(),
                            cat.clone(),
                            type_.clone(),
                            list(vec![msg.clone()]),
                        ]),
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
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:NTEventLogHandler.close`
fn ntevent_log_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(world, "logging:Handler.close", Args::new([this.clone()])).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:HTTPHandler.__init__`
fn httphandler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let url = locals.take("url");
        let mut method = locals.take("method");
        let secure = locals.take("secure");
        let credentials = locals.take("credentials");
        let context = locals.take("context");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        method = world.call(&method, "upper", Args::default()).await?;
        if !contains(world, &list(vec![text("GET"), text("POST")]), &method).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("method must be GET or POST")]),
                )
                .await?,
            )
            .await);
        }
        if !world.is_true(&secure).await? && !context.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("context parameter only makes sense with secure=True")]),
                )
                .await?,
            )
            .await);
        }
        world.set(&this, "host", host.clone()).await?;
        world.set(&this, "url", url.clone()).await?;
        world.set(&this, "method", method.clone()).await?;
        world.set(&this, "secure", secure.clone()).await?;
        world.set(&this, "credentials", credentials.clone()).await?;
        world.set(&this, "context", context.clone()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:HTTPHandler.mapLogRecord`
fn httphandler_map_log_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        world.get(&record, "__dict__").await
    })
}

/// `logging.handlers:HTTPHandler.getConnection`
fn httphandler_get_connection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let secure = locals.take("secure");
        let http = world.look_up("http").await?;
        let mut connection = Val::None;
        if world.is_true(&secure).await? {
            connection = world
                .call(
                    &world.get(&http, "client").await?,
                    "HTTPSConnection",
                    Args::new([host.clone()]).with("context", world.get(&this, "context").await?),
                )
                .await?;
        } else {
            connection = world
                .call(
                    &world.get(&http, "client").await?,
                    "HTTPConnection",
                    Args::new([host.clone()]),
                )
                .await?;
        }
        Ok(connection.clone())
    })
}

/// `logging.handlers:HTTPHandler.emit`
fn httphandler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let urllib = world.look_up("urllib").await?;
            let mut host = world.get(&this, "host").await?;
            let h = world
                .call(
                    &this,
                    "getConnection",
                    Args::new([host.clone(), world.get(&this, "secure").await?]),
                )
                .await?;
            let mut url = world.get(&this, "url").await?;
            let data = world
                .call(
                    &world.get(&urllib, "parse").await?,
                    "urlencode",
                    Args::new([world
                        .call(&this, "mapLogRecord", Args::new([record.clone()]))
                        .await?]),
                )
                .await?;
            if equal(world, &world.get(&this, "method").await?, &text("GET")).await? {
                let mut sep = Val::None;
                if ordered(
                    world,
                    &world.call(&url, "find", Args::new([text("?")])).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_ge,
                )
                .await?
                {
                    sep = text("&");
                } else {
                    sep = text("?");
                }
                url = op(
                    world,
                    Op::Add,
                    &url,
                    &op(
                        world,
                        Op::Mod,
                        &text("%c%s"),
                        &Val::tuple([sep.clone(), data.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
            world
                .call(
                    &h,
                    "putrequest",
                    Args::new([world.get(&this, "method").await?, url.clone()]),
                )
                .await?;
            let i = world.call(&host, "find", Args::new([text(":")])).await?;
            if ordered(world, &i, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                host = item(
                    world,
                    &host,
                    &slice(world, Val::None, i.clone(), Val::None).await?,
                )
                .await?;
            }
            if equal(world, &world.get(&this, "method").await?, &text("POST")).await? {
                world
                    .call(
                        &h,
                        "putheader",
                        Args::new([
                            text("Content-type"),
                            text("application/x-www-form-urlencoded"),
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &h,
                        "putheader",
                        Args::new([
                            text("Content-length"),
                            call(
                                world,
                                "builtins:str",
                                Args::new([
                                    call(world, "builtins:len", Args::new([data.clone()])).await?
                                ]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
            }
            if world
                .is_true(&world.get(&this, "credentials").await?)
                .await?
            {
                let base64 = world.look_up("base64").await?;
                let mut s = world
                    .call(
                        &op(
                            world,
                            Op::Mod,
                            &text("%s:%s"),
                            &world.get(&this, "credentials").await?,
                        )
                        .await?,
                        "encode",
                        Args::new([text("utf-8")]),
                    )
                    .await?;
                s = op(
                    world,
                    Op::Add,
                    &text("Basic "),
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(&base64, "b64encode", Args::new([s.clone()]))
                                        .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "decode",
                            Args::new([text("ascii")]),
                        )
                        .await?,
                )
                .await?;
                world
                    .call(
                        &h,
                        "putheader",
                        Args::new([text("Authorization"), s.clone()]),
                    )
                    .await?;
            }
            world.call(&h, "endheaders", Args::default()).await?;
            if equal(world, &world.get(&this, "method").await?, &text("POST")).await? {
                world
                    .call(
                        &h,
                        "send",
                        Args::new([world
                            .call(&data, "encode", Args::new([text("utf-8")]))
                            .await?]),
                    )
                    .await?;
            }
            world.call(&h, "getresponse", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `logging.handlers:BufferingHandler.__init__`
fn buffering_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let capacity = locals.take("capacity");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        world.set(&this, "capacity", capacity.clone()).await?;
        world.set(&this, "buffer", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:BufferingHandler.shouldFlush`
fn buffering_handler_should_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "buffer").await?]),
                )
                .await?,
                &world.get(&this, "capacity").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?,
        ))
    })
}

/// `logging.handlers:BufferingHandler.emit`
fn buffering_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .call(
                &world.get(&this, "buffer").await?,
                "append",
                Args::new([record.clone()]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&this, "shouldFlush", Args::new([record.clone()]))
                    .await?,
            )
            .await?
        {
            world.call(&this, "flush", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:BufferingHandler.flush`
fn buffering_handler_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&world.get(&this, "buffer").await?, "clear", Args::default())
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

/// `logging.handlers:BufferingHandler.close`
fn buffering_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let done_1 = block(async {
            world.call(&this, "flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            call(world, "logging:Handler.close", Args::new([this.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:MemoryHandler.__init__`
fn memory_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let capacity = locals.take("capacity");
        let flushlevel = locals.take("flushLevel");
        let target = locals.take("target");
        let flushonclose = locals.take("flushOnClose");
        world
            .call(
                &world.look_up("logging.handlers:BufferingHandler").await?,
                "__init__",
                Args::new([this.clone(), capacity.clone()]),
            )
            .await?;
        world.set(&this, "flushLevel", flushlevel.clone()).await?;
        world.set(&this, "target", target.clone()).await?;
        world
            .set(&this, "flushOnClose", flushonclose.clone())
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:MemoryHandler.shouldFlush`
fn memory_handler_should_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        Ok(Val::Bool(
            (ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "buffer").await?]),
                )
                .await?,
                &world.get(&this, "capacity").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
                || (ordered(
                    world,
                    &world.get(&record, "levelno").await?,
                    &world.get(&this, "flushLevel").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?),
        ))
    })
}

/// `logging.handlers:MemoryHandler.setTarget`
fn memory_handler_set_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let target = locals.take("target");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "target", target.clone()).await?;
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

/// `logging.handlers:MemoryHandler.flush`
fn memory_handler_flush(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.is_true(&world.get(&this, "target").await?).await? {
                let mut each_3 = Each::of(world, &world.get(&this, "buffer").await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let record = thing_4;
                    world
                        .call(
                            &world.get(&this, "target").await?,
                            "handle",
                            Args::new([record.clone()]),
                        )
                        .await?;
                }
                world
                    .call(&world.get(&this, "buffer").await?, "clear", Args::default())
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

/// `logging.handlers:MemoryHandler.close`
fn memory_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let done_1 = block(async {
            if world
                .is_true(&world.get(&this, "flushOnClose").await?)
                .await?
            {
                world.call(&this, "flush", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            let scope_3 = world.get(&this, "lock").await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                world.set(&this, "target", Val::None).await?;
                world
                    .call(
                        &world.look_up("logging.handlers:BufferingHandler").await?,
                        "close",
                        Args::new([this.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueHandler.__init__`
fn queue_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let queue = locals.take("queue");
        call(world, "logging:Handler.__init__", Args::new([this.clone()])).await?;
        world.set(&this, "queue", queue.clone()).await?;
        world.set(&this, "listener", Val::None).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueHandler.enqueue`
fn queue_handler_enqueue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .call(
                &world.get(&this, "queue").await?,
                "put_nowait",
                Args::new([record.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueHandler.prepare`
fn queue_handler_prepare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut record = locals.take("record");
        let msg = world
            .call(&this, "format", Args::new([record.clone()]))
            .await?;
        record = call(world, "copy:copy", Args::new([record.clone()])).await?;
        world.set(&record, "message", msg.clone()).await?;
        world.set(&record, "msg", msg.clone()).await?;
        world.set(&record, "args", Val::None).await?;
        world.set(&record, "exc_info", Val::None).await?;
        world.set(&record, "exc_text", Val::None).await?;
        world.set(&record, "stack_info", Val::None).await?;
        Ok(record.clone())
    })
}

/// `logging.handlers:QueueHandler.emit`
fn queue_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            world
                .call(
                    &this,
                    "enqueue",
                    Args::new([world
                        .call(&this, "prepare", Args::new([record.clone()]))
                        .await?]),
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

/// `logging.handlers:QueueListener.__init__`
fn queue_listener_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let queue = locals.take("queue");
        let handlers = locals.take("handlers");
        let respect_handler_level = locals.take("respect_handler_level");
        world.set(&this, "queue", queue.clone()).await?;
        world.set(&this, "handlers", handlers.clone()).await?;
        world.set(&this, "_thread", Val::None).await?;
        world
            .set(
                &this,
                "respect_handler_level",
                respect_handler_level.clone(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueListener.__enter__`
fn queue_listener_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "start", Args::default()).await?;
        Ok(this.clone())
    })
}

/// `logging.handlers:QueueListener.__exit__`
fn queue_listener_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&this, "stop", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueListener.dequeue`
fn queue_listener_dequeue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let block_ = locals.take("block");
        world
            .call(
                &world.get(&this, "queue").await?,
                "get",
                Args::new([block_.clone()]),
            )
            .await
    })
}

/// `logging.handlers:QueueListener.start`
fn queue_listener_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if !world.get(&this, "_thread").await?.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Listener already started")]),
                )
                .await?,
            )
            .await);
        }
        let value_1 = call(
            world,
            "threading:Thread",
            Args::default().with("target", world.get(&this, "_monitor").await?),
        )
        .await?;
        world.set(&this, "_thread", value_1.clone()).await?;
        let t = value_1.clone();
        world.set(&t, "daemon", Val::Bool(true)).await?;
        world.call(&t, "start", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueListener.prepare`
fn queue_listener_prepare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let record = locals.take("record");
        Ok(record.clone())
    })
}

/// `logging.handlers:QueueListener.handle`
fn queue_listener_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut record = locals.take("record");
        record = world
            .call(&this, "prepare", Args::new([record.clone()]))
            .await?;
        let mut process = Val::None;
        let mut each_1 = Each::of(world, &world.get(&this, "handlers").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let handler = thing_2;
            if !(world
                .is_true(&world.get(&this, "respect_handler_level").await?)
                .await?)
            {
                process = Val::Bool(true);
            } else {
                process = Val::Bool(
                    ordered(
                        world,
                        &world.get(&record, "levelno").await?,
                        &world.get(&handler, "level").await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?,
                );
            }
            if world.is_true(&process).await? {
                world
                    .call(&handler, "handle", Args::new([record.clone()]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueListener._monitor`
fn queue_listener_monitor(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let q = world.get(&this, "queue").await?;
        let has_task_done = call(
            world,
            "builtins:hasattr",
            Args::new([q.clone(), text("task_done")]),
        )
        .await?;
        let mut record = Val::None;
        loop {
            let mut done_1 = block(async {
                record = world
                    .call(&this, "dequeue", Args::new([Val::Bool(true)]))
                    .await?;
                if is_same(&record, &world.get(&this, "_sentinel").await?) {
                    if world.is_true(&has_task_done).await? {
                        world.call(&q, "task_done", Args::default()).await?;
                    }
                    return Ok(Flow::Break);
                }
                world
                    .call(&this, "handle", Args::new([record.clone()]))
                    .await?;
                if world.is_true(&has_task_done).await? {
                    world.call(&q, "task_done", Args::default()).await?;
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.look_up("queue:Empty").await?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Break);
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueListener.enqueue_sentinel`
fn queue_listener_enqueue_sentinel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "queue").await?,
                "put_nowait",
                Args::new([world.get(&this, "_sentinel").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `logging.handlers:QueueListener.stop`
fn queue_listener_stop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "_thread").await?).await? {
            world
                .call(&this, "enqueue_sentinel", Args::default())
                .await?;
            world
                .call(&world.get(&this, "_thread").await?, "join", Args::default())
                .await?;
            world.set(&this, "_thread", Val::None).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "logging.handlers:BaseRotatingHandler.__init__",
        base_rotating_handler_init
    ),
    code!(
        "logging.handlers:BaseRotatingHandler.emit",
        base_rotating_handler_emit
    ),
    code!(
        "logging.handlers:BaseRotatingHandler.rotation_filename",
        base_rotating_handler_rotation_filename
    ),
    code!(
        "logging.handlers:BaseRotatingHandler.rotate",
        base_rotating_handler_rotate
    ),
    code!(
        "logging.handlers:RotatingFileHandler.__init__",
        rotating_file_handler_init
    ),
    code!(
        "logging.handlers:RotatingFileHandler.doRollover",
        rotating_file_handler_do_rollover
    ),
    code!(
        "logging.handlers:RotatingFileHandler.shouldRollover",
        rotating_file_handler_should_rollover
    ),
    code!(
        "logging.handlers:TimedRotatingFileHandler.__init__",
        timed_rotating_file_handler_init
    ),
    code!(
        "logging.handlers:TimedRotatingFileHandler.computeRollover",
        timed_rotating_file_handler_compute_rollover
    ),
    code!(
        "logging.handlers:TimedRotatingFileHandler.shouldRollover",
        timed_rotating_file_handler_should_rollover
    ),
    code!(
        "logging.handlers:TimedRotatingFileHandler.getFilesToDelete",
        timed_rotating_file_handler_get_files_to_delete
    ),
    code!(
        "logging.handlers:TimedRotatingFileHandler.doRollover",
        timed_rotating_file_handler_do_rollover
    ),
    code!(
        "logging.handlers:WatchedFileHandler.__init__",
        watched_file_handler_init
    ),
    code!(
        "logging.handlers:WatchedFileHandler._statstream",
        watched_file_handler_statstream
    ),
    code!(
        "logging.handlers:WatchedFileHandler.reopenIfNeeded",
        watched_file_handler_reopen_if_needed
    ),
    code!(
        "logging.handlers:WatchedFileHandler.emit",
        watched_file_handler_emit
    ),
    code!(
        "logging.handlers:SocketHandler.__init__",
        socket_handler_init
    ),
    code!(
        "logging.handlers:SocketHandler.makeSocket",
        socket_handler_make_socket
    ),
    code!(
        "logging.handlers:SocketHandler.createSocket",
        socket_handler_create_socket
    ),
    code!("logging.handlers:SocketHandler.send", socket_handler_send),
    code!(
        "logging.handlers:SocketHandler.makePickle",
        socket_handler_make_pickle
    ),
    code!(
        "logging.handlers:SocketHandler.handleError",
        socket_handler_handle_error
    ),
    code!("logging.handlers:SocketHandler.emit", socket_handler_emit),
    code!("logging.handlers:SocketHandler.close", socket_handler_close),
    code!(
        "logging.handlers:DatagramHandler.__init__",
        datagram_handler_init
    ),
    code!(
        "logging.handlers:DatagramHandler.makeSocket",
        datagram_handler_make_socket
    ),
    code!(
        "logging.handlers:DatagramHandler.send",
        datagram_handler_send
    ),
    code!(
        "logging.handlers:SysLogHandler.__init__",
        sys_log_handler_init
    ),
    code!(
        "logging.handlers:SysLogHandler._connect_unixsocket",
        sys_log_handler_connect_unixsocket
    ),
    code!(
        "logging.handlers:SysLogHandler.createSocket",
        sys_log_handler_create_socket
    ),
    code!(
        "logging.handlers:SysLogHandler.encodePriority",
        sys_log_handler_encode_priority
    ),
    code!(
        "logging.handlers:SysLogHandler.close",
        sys_log_handler_close
    ),
    code!(
        "logging.handlers:SysLogHandler.mapPriority",
        sys_log_handler_map_priority
    ),
    code!("logging.handlers:SysLogHandler.emit", sys_log_handler_emit),
    code!("logging.handlers:SMTPHandler.__init__", smtphandler_init),
    code!(
        "logging.handlers:SMTPHandler.getSubject",
        smtphandler_get_subject
    ),
    code!("logging.handlers:SMTPHandler.emit", smtphandler_emit),
    code!(
        "logging.handlers:NTEventLogHandler.__init__",
        ntevent_log_handler_init
    ),
    code!(
        "logging.handlers:NTEventLogHandler.getMessageID",
        ntevent_log_handler_get_message_id
    ),
    code!(
        "logging.handlers:NTEventLogHandler.getEventCategory",
        ntevent_log_handler_get_event_category
    ),
    code!(
        "logging.handlers:NTEventLogHandler.getEventType",
        ntevent_log_handler_get_event_type
    ),
    code!(
        "logging.handlers:NTEventLogHandler.emit",
        ntevent_log_handler_emit
    ),
    code!(
        "logging.handlers:NTEventLogHandler.close",
        ntevent_log_handler_close
    ),
    code!("logging.handlers:HTTPHandler.__init__", httphandler_init),
    code!(
        "logging.handlers:HTTPHandler.mapLogRecord",
        httphandler_map_log_record
    ),
    code!(
        "logging.handlers:HTTPHandler.getConnection",
        httphandler_get_connection
    ),
    code!("logging.handlers:HTTPHandler.emit", httphandler_emit),
    code!(
        "logging.handlers:BufferingHandler.__init__",
        buffering_handler_init
    ),
    code!(
        "logging.handlers:BufferingHandler.shouldFlush",
        buffering_handler_should_flush
    ),
    code!(
        "logging.handlers:BufferingHandler.emit",
        buffering_handler_emit
    ),
    code!(
        "logging.handlers:BufferingHandler.flush",
        buffering_handler_flush
    ),
    code!(
        "logging.handlers:BufferingHandler.close",
        buffering_handler_close
    ),
    code!(
        "logging.handlers:MemoryHandler.__init__",
        memory_handler_init
    ),
    code!(
        "logging.handlers:MemoryHandler.shouldFlush",
        memory_handler_should_flush
    ),
    code!(
        "logging.handlers:MemoryHandler.setTarget",
        memory_handler_set_target
    ),
    code!("logging.handlers:MemoryHandler.flush", memory_handler_flush),
    code!("logging.handlers:MemoryHandler.close", memory_handler_close),
    code!("logging.handlers:QueueHandler.__init__", queue_handler_init),
    code!(
        "logging.handlers:QueueHandler.enqueue",
        queue_handler_enqueue
    ),
    code!(
        "logging.handlers:QueueHandler.prepare",
        queue_handler_prepare
    ),
    code!("logging.handlers:QueueHandler.emit", queue_handler_emit),
    code!(
        "logging.handlers:QueueListener.__init__",
        queue_listener_init
    ),
    code!(
        "logging.handlers:QueueListener.__enter__",
        queue_listener_enter
    ),
    code!(
        "logging.handlers:QueueListener.__exit__",
        queue_listener_exit
    ),
    code!(
        "logging.handlers:QueueListener.dequeue",
        queue_listener_dequeue
    ),
    code!("logging.handlers:QueueListener.start", queue_listener_start),
    code!(
        "logging.handlers:QueueListener.prepare",
        queue_listener_prepare
    ),
    code!(
        "logging.handlers:QueueListener.handle",
        queue_listener_handle
    ),
    code!(
        "logging.handlers:QueueListener._monitor",
        queue_listener_monitor
    ),
    code!(
        "logging.handlers:QueueListener.enqueue_sentinel",
        queue_listener_enqueue_sentinel
    ),
    code!("logging.handlers:QueueListener.stop", queue_listener_stop),
];
