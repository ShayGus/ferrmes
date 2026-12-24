//! `hermes_logging` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_logging:_portalocker_probe`
fn portalocker_probe(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
            return Ok(Val::Bool(true));
        }
        let mut portalocker = Val::None;
        let mut tempfile = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            portalocker = world.look_up("portalocker").await?;
            tempfile = world.look_up("tempfile").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    put_global(
                        world,
                        "hermes_logging",
                        "_WINDOWS_CLH_FALLBACK_REASON",
                        call(world, "builtins:repr", Args::new([exc.clone()])).await?,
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
        let [part_3, part_4] = unpack(
            world,
            &world
                .call(
                    &tempfile,
                    "mkstemp",
                    Args::default().with("prefix", text("hermes-portalocker-")),
                )
                .await?,
        )
        .await?;
        let fd = part_3;
        let path = part_4;
        let mut done_5 = block(async {
            let scope_6 = call(world, "os:fdopen", Args::new([fd.clone(), text("r+b")])).await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                let stream = entered_8;
                world
                    .call(
                        &portalocker,
                        "lock",
                        Args::new([stream.clone(), world.get(&portalocker, "LOCK_EX").await?]),
                    )
                    .await?;
                world
                    .call(&portalocker, "unlock", Args::new([stream.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_5 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_9.clone());
                done_5 = block(async {
                    put_global(
                        world,
                        "hermes_logging",
                        "_WINDOWS_CLH_FALLBACK_REASON",
                        call(world, "builtins:repr", Args::new([exc.clone()])).await?,
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_10 = block(async {
            let mut done_11 = block(async {
                call(world, "os:unlink", Args::new([path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_12) = &done_11 {
                let error_12 = error_12.clone();
                if takes(world, &error_12, &world.name("builtins:OSError")?).await? {
                    done_11 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_11? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_10 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_logging:_line_buffer_piped_stdout`
fn line_buffer_piped_stdout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stream = world.look_up("sys:stdout").await?;
        if stream.is_none()
            || (is_same(
                &stream,
                &world
                    .look_up("hermes_logging:_line_buffered_stdout")
                    .await?,
            ))
        {
            return Ok(Val::None);
        }
        if matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([stream.clone(), text("line_buffering"), Val::Bool(false)])
            )
            .await?,
            Val::Bool(true)
        ) {
            put_global(
                world,
                "hermes_logging",
                "_line_buffered_stdout",
                stream.clone(),
            )
            .await?;
            return Ok(Val::None);
        }
        let reconfigure = call(
            world,
            "builtins:getattr",
            Args::new([stream.clone(), text("reconfigure"), Val::None]),
        )
        .await?;
        if reconfigure.is_none() {
            return Ok(Val::None);
        }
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
            if !(world
                .is_true(&world.call(&stream, "isatty", Args::default()).await?)
                .await?)
            {
                world
                    .call(
                        &reconfigure,
                        "__call__",
                        Args::default().with("line_buffering", Val::Bool(true)),
                    )
                    .await?;
                put_global(
                    world,
                    "hermes_logging",
                    "_line_buffered_stdout",
                    stream.clone(),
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

/// `hermes_logging:_safe_stderr`
fn safe_stderr(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stream = world.look_up("sys:stderr").await?;
        let encoding = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([stream.clone(), text("encoding"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("utf-8")
            }
        };
        if contains(
            world,
            &Val::tuple([text("utf8"), text("utf8surrogateescape")]),
            &world
                .call(
                    &world.call(&encoding, "lower", Args::default()).await?,
                    "replace",
                    Args::new([text("-"), text("")]),
                )
                .await?,
        )
        .await?
        {
            return Ok(stream.clone());
        }
        let mut done_2 = block(async {
            let wrapped = call(
                world,
                "io:TextIOWrapper",
                Args::new([world.get(&stream, "buffer").await?])
                    .with("encoding", text("utf-8"))
                    .with("errors", text("replace"))
                    .with("line_buffering", Val::Bool(true)),
            )
            .await?;
            world
                .set(
                    &wrapped,
                    "close",
                    world.closure(
                        "hermes_logging:_safe_stderr.<locals>.<lambda>",
                        &[],
                        safe_stderr_lambda,
                        vec![],
                        &[],
                    ),
                )
                .await?;
            return Ok(Flow::Return(wrapped.clone()));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(stream.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_safe_stderr.<locals>.<lambda>`
fn safe_stderr_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_logging:_RedactingStdio.__init__`
fn redacting_stdio_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = locals.take("stream");
        world.set(&this, "_stream", stream.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_RedactingStdio.write`
fn redacting_stdio_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let text_ = locals.take("text");
        let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
        world
            .call(
                &world.get(&this, "_stream").await?,
                "write",
                Args::new([
                    if world
                        .is_instance(&text_, &world.name("builtins:str")?)
                        .await?
                    {
                        world
                            .call(
                                &redact_sensitive_text,
                                "__call__",
                                Args::new([text_.clone()]),
                            )
                            .await?
                    } else {
                        text_.clone()
                    },
                ]),
            )
            .await
    })
}

/// `hermes_logging:_RedactingStdio.__getattr__`
fn redacting_stdio_getattr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let name = locals.take("name");
        call(
            world,
            "builtins:getattr",
            Args::new([world.get(&this, "_stream").await?, name.clone()]),
        )
        .await
    })
}

/// `hermes_logging:redact_detached_stdio`
fn redact_detached_stdio(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(world, &Val::tuple([text("stdout"), text("stderr")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let stream = call(
                world,
                "builtins:getattr",
                Args::new([world.look_up("sys").await?, name.clone()]),
            )
            .await?;
            if !stream.is_none()
                && !(world
                    .is_instance(
                        &stream,
                        &world.look_up("hermes_logging:_RedactingStdio").await?,
                    )
                    .await?)
            {
                call(
                    world,
                    "builtins:setattr",
                    Args::new([
                        world.look_up("sys").await?,
                        name.clone(),
                        call(
                            world,
                            "hermes_logging:_RedactingStdio",
                            Args::new([stream.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_is_windows_concurrent_log_lock_timeout`
fn is_windows_concurrent_log_lock_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_2 = Val::Bool(
                equal(world, &world.look_up("sys:platform").await?, &text("win32")).await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(&exc, &world.name("builtins:RuntimeError")?)
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            contains(
                                world,
                                &call(world, "builtins:str", Args::new([exc.clone()])).await?,
                                &text("Cannot acquire lock after 20 attempts"),
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_logging:_warn_windows_lock_timeout_once`
fn warn_windows_lock_timeout_once(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("hermes_logging:_windows_lock_timeout_warn_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(
                    &world
                        .look_up("hermes_logging:_windows_lock_timeout_warned")
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            put_global(
                world,
                "hermes_logging",
                "_windows_lock_timeout_warned",
                Val::Bool(true),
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
        world.call(&call(world, "logging:getLogger", Args::new([text("hermes_logging")])).await?, "warning", Args::new([text("concurrent-log-handler timed out acquiring the cross-process log lock; this and later records were dropped (the Desktop slash-worker surface stays clean, but file logging is degraded).")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_is_unavailable_log_stream`
fn is_unavailable_log_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok({
            let first_4 = call(
                world,
                "hermes_logging:is_disk_full_error",
                Args::new([exc.clone()]),
            )
            .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_2 = {
                        let first_3 = Val::Bool(
                            world
                                .is_instance(&exc, &world.name("builtins:OSError")?)
                                .await?,
                        );
                        if world.is_true(&first_3).await? {
                            Val::Bool(
                                equal(
                                    world,
                                    &world.get(&exc, "errno").await?,
                                    &world.look_up("errno:EIO").await?,
                                )
                                .await?,
                            )
                        } else {
                            first_3
                        }
                    };
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                world
                                    .is_instance(&exc, &world.name("builtins:ValueError")?)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    contains(
                                        world,
                                        &world
                                            .call(
                                                &call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([exc.clone()]),
                                                )
                                                .await?,
                                                "lower",
                                                Args::default(),
                                            )
                                            .await?,
                                        &text("closed file"),
                                    )
                                    .await?,
                                )
                            } else {
                                first_1
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `hermes_logging:_quiet_noisy_loggers`
fn quiet_noisy_loggers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut each_1 = Each::of(
            world,
            &world.look_up("hermes_logging:_NOISY_LOGGERS").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            world
                .call(
                    &call(world, "logging:getLogger", Args::new([name.clone()])).await?,
                    "setLevel",
                    Args::new([world.look_up("logging:WARNING").await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:set_session_context`
fn set_session_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let new_1 = session_id.clone();
        world
            .set(
                &world.look_up("hermes_logging:_session_context").await?,
                "session_id",
                new_1,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:clear_session_context`
fn clear_session_context(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let new_1 = Val::None;
        world
            .set(
                &world.look_up("hermes_logging:_session_context").await?,
                "session_id",
                new_1,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_install_session_record_factory`
fn install_session_record_factory(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_factory =
            Shared::of(call(world, "logging:getLogRecordFactory", Args::default()).await?);
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        current_factory.get(),
                        text("_hermes_session_injector"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let session_record_factory = world.closure(
            "hermes_logging:_install_session_record_factory.<locals>._session_record_factory",
            &[],
            install_session_record_factory_session_record_factory,
            vec![
                Param {
                    name: "args",
                    kind: "*",
                    default: None,
                },
                Param {
                    name: "kwargs",
                    kind: "**",
                    default: None,
                },
            ],
            &[("current_factory", &current_factory)],
        );
        world
            .set(
                &session_record_factory,
                "_hermes_session_injector",
                Val::Bool(true),
            )
            .await?;
        call(
            world,
            "logging:setLogRecordFactory",
            Args::new([session_record_factory.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_install_session_record_factory.<locals>._session_record_factory`
fn install_session_record_factory_session_record_factory(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let current_factory = locals.shared("current_factory");
        let record = world
            .call(
                &current_factory.get(),
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        let sid = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("hermes_logging:_session_context").await?,
                text("session_id"),
                Val::None,
            ]),
        )
        .await?;
        world
            .set(
                &record,
                "session_tag",
                if world.is_true(&sid).await? {
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str(" [");
                        shown_1 += &shown(world, &sid, ' ', "").await?;
                        shown_1.push_str("]");
                        Val::from(shown_1)
                    }
                } else {
                    text("")
                },
            )
            .await?;
        let mut done_2 = block(async {
            world
                .set(
                    &record,
                    "hermes_home",
                    call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(
                                &call(world, "hermes_logging:get_hermes_home", Args::default())
                                    .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    world.set(&record, "hermes_home", text("")).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(record.clone())
    })
}

/// `hermes_logging:canonical_logger_name`
fn canonical_logger_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(&name, "removeprefix", Args::new([text("hermes_agent.")]))
            .await
    })
}

/// `hermes_logging:display_record`
fn display_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut record = locals.take("record");
        let shown_ = call(
            world,
            "hermes_logging:canonical_logger_name",
            Args::new([world.get(&record, "name").await?]),
        )
        .await?;
        if equal(world, &shown_, &world.get(&record, "name").await?).await? {
            return Ok(record.clone());
        }
        record = call(world, "copy:copy", Args::new([record.clone()])).await?;
        world.set(&record, "name", shown_.clone()).await?;
        Ok(record.clone())
    })
}

/// `hermes_logging:DisplayNameFormatter.formatMessage`
fn display_name_formatter_format_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:DisplayNameFormatter"),
                        this.clone(),
                    ]),
                )
                .await?,
                "formatMessage",
                Args::new([call(
                    world,
                    "hermes_logging:display_record",
                    Args::new([record.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_logging:_ComponentFilter.__init__`
fn component_filter_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let prefixes = locals.take("prefixes");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ComponentFilter"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default(),
            )
            .await?;
        world
            .set(
                &this,
                "_prefixes",
                call(world, "builtins:tuple", Args::new([prefixes.clone()])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_ComponentFilter.filter`
fn component_filter_filter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .call(
                &call(
                    world,
                    "hermes_logging:canonical_logger_name",
                    Args::new([world.get(&record, "name").await?]),
                )
                .await?,
                "startswith",
                Args::new([world.get(&this, "_prefixes").await?]),
            )
            .await
    })
}

/// `hermes_logging:_known_log_homes`
fn known_log_homes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let homes = call(world, "builtins:set", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_logging:_queued_file_handlers")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let handler = thing_2;
            if world
                .is_instance(
                    &handler,
                    &world
                        .look_up("hermes_logging:_ProfileRoutingFileHandler")
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &homes,
                        "add",
                        Args::new([world.get(&handler, "_default_home").await?]),
                    )
                    .await?;
                world
                    .call(
                        &homes,
                        "update",
                        Args::new([world.get(&handler, "_profile_homes").await?]),
                    )
                    .await?;
            } else if world
                .is_instance(
                    &handler,
                    &world.look_up("hermes_logging:RotatingFileHandler").await?,
                )
                .await?
            {
                let mut done_3 = block(async {
                    world
                        .call(
                            &homes,
                            "add",
                            Args::new([world
                                .get(
                                    &world
                                        .call(
                                            &call(
                                                world,
                                                "hermes_logging:Path",
                                                Args::new([world
                                                    .get(&handler, "baseFilename")
                                                    .await?]),
                                            )
                                            .await?,
                                            "resolve",
                                            Args::default(),
                                        )
                                        .await?,
                                    "parent.parent",
                                )
                                .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(
                        world,
                        &error_4,
                        &Val::tuple([
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                            world.name("builtins:OSError")?,
                        ]),
                    )
                    .await?
                    {
                        done_3 = block(async {
                            return Ok(Flow::Continue);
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
        }
        Ok(homes.clone())
    })
}

/// `hermes_logging:_adopt_secondary_home`
fn adopt_secondary_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = world
                .call(
                    &world
                        .call(
                            &call(world, "hermes_logging:Path", Args::new([home.clone()])).await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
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
                    world.name("builtins:OSError")?,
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
        let mut known = Val::None;
        let scope_3 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            known = call(world, "hermes_logging:_known_log_homes", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&known).await? || (contains(world, &known, &resolved).await?) {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_logging:enable_profile_log_routing",
            Args::new([list({
                let mut all_5 = Vec::new();
                all_5.extend(
                    world
                        .items(&call(world, "builtins:sorted", Args::new([known.clone()])).await?)
                        .await?,
                );
                all_5.push(resolved.clone());
                all_5
            })]),
        )
        .await
    })
}

/// `hermes_logging:setup_logging`
fn setup_logging(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home = locals.take("hermes_home");
        let log_level = locals.take("log_level");
        let max_size_mb = locals.take("max_size_mb");
        let backup_count = locals.take("backup_count");
        let mode = locals.take("mode");
        let force = locals.take("force");
        let home = {
            let first_1 = hermes_home.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_logging:get_hermes_home", Args::default()).await?
            }
        };
        let log_dir = call(
            world,
            "hermes_logging:mkdir_under_hermes_home",
            Args::new([op(world, Op::Div, &home, &text("logs")).await?]),
        )
        .await?;
        call(
            world,
            "hermes_logging:_line_buffer_piped_stdout",
            Args::default(),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_logging:_adopt_secondary_home",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(log_dir.clone());
        }
        let [part_2, part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_logging:_read_logging_config",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let cfg_level = part_2;
        let cfg_max_size = part_3;
        let cfg_backup = part_4;
        let level_name = world
            .call(
                &{
                    let first_6 = log_level.clone();
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        {
                            let first_5 = cfg_level.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("INFO")
                            }
                        }
                    }
                },
                "upper",
                Args::default(),
            )
            .await?;
        let level = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("logging").await?,
                level_name.clone(),
                world.look_up("logging:INFO").await?,
            ]),
        )
        .await?;
        let max_bytes = op(
            world,
            Op::Mul,
            &op(
                world,
                Op::Mul,
                &{
                    let first_8 = max_size_mb.clone();
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        {
                            let first_7 = cfg_max_size.clone();
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                Val::Int(5)
                            }
                        }
                    }
                },
                &Val::Int(1024),
            )
            .await?,
            &Val::Int(1024),
        )
        .await?;
        let backups = {
            let first_10 = backup_count.clone();
            if world.is_true(&first_10).await? {
                first_10
            } else {
                {
                    let first_9 = cfg_backup.clone();
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        Val::Int(3)
                    }
                }
            }
        };
        let redactingformatter = world.look_up("agent.redact:RedactingFormatter").await?;
        let root = call(world, "logging:getLogger", Args::default()).await?;
        let handler_specs = Val::tuple([
            Val::tuple([
                text("agent.log"),
                level.clone(),
                max_bytes.clone(),
                backups.clone(),
                Val::None,
            ]),
            Val::tuple([
                text("errors.log"),
                world.look_up("logging:WARNING").await?,
                op(
                    world,
                    Op::Mul,
                    &op(world, Op::Mul, &Val::Int(2), &Val::Int(1024)).await?,
                    &Val::Int(1024),
                )
                .await?,
                Val::Int(2),
                Val::None,
            ]),
            Val::tuple([
                text("gateway.log"),
                world.look_up("logging:INFO").await?,
                op(
                    world,
                    Op::Mul,
                    &op(world, Op::Mul, &Val::Int(5), &Val::Int(1024)).await?,
                    &Val::Int(1024),
                )
                .await?,
                Val::Int(3),
                text("gateway"),
            ]),
            Val::tuple([
                text("gui.log"),
                world.look_up("logging:INFO").await?,
                op(
                    world,
                    Op::Mul,
                    &op(world, Op::Mul, &Val::Int(10), &Val::Int(1024)).await?,
                    &Val::Int(1024),
                )
                .await?,
                Val::Int(5),
                text("gui"),
            ]),
        ]);
        let mut each_11 = Each::of(world, &handler_specs).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14, part_15, part_16, part_17] = unpack(world, &thing_12).await?;
            let filename = part_13;
            let lvl = part_14;
            let size = part_15;
            let count = part_16;
            let component = part_17;
            if !component.is_none() && (!equal(world, &mode, &component).await?) {
                continue;
            }
            call(
                world,
                "hermes_logging:_add_rotating_handler",
                Args::new([op(world, Op::Div, &log_dir, &filename).await?])
                    .with("level", lvl.clone())
                    .with("max_bytes", size.clone())
                    .with("backup_count", count.clone())
                    .with(
                        "formatter",
                        world
                            .call(
                                &redactingformatter,
                                "__call__",
                                Args::new([world.look_up("hermes_logging:_LOG_FORMAT").await?]),
                            )
                            .await?,
                    )
                    .with(
                        "log_filter",
                        if world.is_true(&component).await? {
                            call(
                                world,
                                "hermes_logging:_ComponentFilter",
                                Args::new([item(
                                    world,
                                    &world.look_up("hermes_logging:COMPONENT_PREFIXES").await?,
                                    &component,
                                )
                                .await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    ),
            )
            .await?;
        }
        if world
            .is_true(
                &world
                    .look_up("hermes_logging:_WINDOWS_CLH_FALLBACK")
                    .await?,
            )
            .await?
            && !(world
                .is_true(&world.look_up("hermes_logging:_fallback_warned").await?)
                .await?)
        {
            put_global(world, "hermes_logging", "_fallback_warned", Val::Bool(true)).await?;
            world.call(&call(world, "logging:getLogger", Args::new([text("hermes_logging")])).await?, "warning", Args::new([text("concurrent-log-handler unavailable on this Windows install (%s); file logging fell back to stdlib rotation without rollover."), { let first_18 = world.look_up("hermes_logging:_WINDOWS_CLH_FALLBACK_REASON").await?;
if world.is_true(&first_18).await? { first_18 } else { text("portalocker probe failed") } }])).await?;
        }
        if world
            .is_true(&world.look_up("hermes_logging:_logging_initialized").await?)
            .await?
            && !world.is_true(&force).await?
        {
            return Ok(log_dir.clone());
        }
        if (equal(
            world,
            &world.get(&root, "level").await?,
            &world.look_up("logging:NOTSET").await?,
        )
        .await?)
            || (ordered(
                world,
                &world.get(&root, "level").await?,
                &level,
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            world
                .call(&root, "setLevel", Args::new([level.clone()]))
                .await?;
        }
        call(
            world,
            "hermes_logging:_quiet_noisy_loggers",
            Args::default(),
        )
        .await?;
        put_global(
            world,
            "hermes_logging",
            "_logging_initialized",
            Val::Bool(true),
        )
        .await?;
        Ok(log_dir.clone())
    })
}

/// `hermes_logging:setup_verbose_logging`
fn setup_verbose_logging(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let redactingformatter = world.look_up("agent.redact:RedactingFormatter").await?;
        let root = call(world, "logging:getLogger", Args::default()).await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &world.get(&root, "handlers").await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let h = thing_4;
                if (world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([h.clone(), text("_hermes_verbose"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::None);
        }
        let handler = call(
            world,
            "logging:StreamHandler",
            Args::new([call(world, "hermes_logging:_safe_stderr", Args::default()).await?]),
        )
        .await?;
        world
            .call(
                &handler,
                "setLevel",
                Args::new([world.look_up("logging:DEBUG").await?]),
            )
            .await?;
        world
            .call(
                &handler,
                "setFormatter",
                Args::new([world
                    .call(
                        &redactingformatter,
                        "__call__",
                        Args::new([world.look_up("hermes_logging:_LOG_FORMAT_VERBOSE").await?])
                            .with("datefmt", text("%H:%M:%S")),
                    )
                    .await?]),
            )
            .await?;
        world
            .set(&handler, "_hermes_verbose", Val::Bool(true))
            .await?;
        world
            .call(&root, "addHandler", Args::new([handler.clone()]))
            .await?;
        if ordered(
            world,
            &world.get(&root, "level").await?,
            &world.look_up("logging:DEBUG").await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &root,
                    "setLevel",
                    Args::new([world.look_up("logging:DEBUG").await?]),
                )
                .await?;
        }
        call(
            world,
            "hermes_logging:_quiet_noisy_loggers",
            Args::default(),
        )
        .await?;
        world
            .call(
                &call(world, "logging:getLogger", Args::new([text("rex-deploy")])).await?,
                "setLevel",
                Args::new([world.look_up("logging:INFO").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_quietly`
fn quietly(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let mut done_1 = block(async {
            world.call(&fn_, "__call__", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_logging:_ManagedRotatingFileHandler.__init__`
fn managed_rotating_file_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let is_managed = world.look_up("hermes_cli.config:is_managed").await?;
        world
            .set(
                &this,
                "_managed",
                world.call(&is_managed, "__call__", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_unavailable_reported", Val::Bool(false))
            .await?;
        world
            .set(&this, "_skip_write_when_dir_missing", Val::Bool(false))
            .await?;
        world
            .set(&this, "skipped_missing_dir", Val::Bool(false))
            .await?;
        world
            .set(&this, "_never_reopen_after_close", Val::Bool(false))
            .await?;
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ManagedRotatingFileHandler"),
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
            .call(&this, "_record_stream_stat", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler._chmod_if_managed`
fn managed_rotating_file_handler_chmod_if_managed(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "_managed").await?).await? {
            let mut done_1 = block(async {
                call(
                    world,
                    "os:chmod",
                    Args::new([world.get(&this, "baseFilename").await?, Val::Int(432)]),
                )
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
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler._record_stream_stat`
fn managed_rotating_file_handler_record_stream_stat(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut st = locals.take("st");
        let mut done_1 = block(async {
            st = {
                let first_2 = st.clone();
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    call(
                        world,
                        "os:stat",
                        Args::new([world.get(&this, "baseFilename").await?]),
                    )
                    .await?
                }
            };
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world.get(&st, "st_dev").await?,
                    world.get(&st, "st_ino").await?,
                ]),
            )
            .await?;
            world.set(&this, "_stat_dev", part_3).await?;
            world.set(&this, "_stat_ino", part_4).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    let [part_6, part_7] =
                        unpack(world, &Val::tuple([Val::None, Val::None])).await?;
                    world.set(&this, "_stat_dev", part_6).await?;
                    world.set(&this, "_stat_ino", part_7).await?;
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

/// `hermes_logging:_ManagedRotatingFileHandler._reopen_stream`
fn managed_rotating_file_handler_reopen_stream(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stat_result = locals.take("stat_result");
        if !world.get(&this, "stream").await?.is_none() {
            call(
                world,
                "hermes_logging:_quietly",
                Args::new([world.get(&this, "stream.close").await?]),
            )
            .await?;
        }
        world.set(&this, "stream", Val::None).await?;
        let mut done_1 = block(async {
            world
                .set(
                    &this,
                    "stream",
                    world.call(&this, "_open", Args::default()).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        world
            .call(
                &this,
                "_record_stream_stat",
                Args::new([stat_result.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler._reopen_if_externally_rotated`
fn managed_rotating_file_handler_reopen_if_externally_rotated(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = call(
                world,
                "os:stat",
                Args::new([world.get(&this, "baseFilename").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    world.call(&this, "_reopen_stream", Args::default()).await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        if (world.get(&this, "_stat_dev").await?.is_none())
            || (world.get(&this, "_stat_ino").await?.is_none())
        {
            world
                .call(&this, "_record_stream_stat", Args::new([st.clone()]))
                .await?;
        } else if !equal(
            world,
            &Val::tuple([
                world.get(&st, "st_dev").await?,
                world.get(&st, "st_ino").await?,
            ]),
            &Val::tuple([
                world.get(&this, "_stat_dev").await?,
                world.get(&this, "_stat_ino").await?,
            ]),
        )
        .await?
        {
            world
                .call(&this, "_reopen_stream", Args::new([st.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler.emit`
fn managed_rotating_file_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        world
            .set(&this, "skipped_missing_dir", Val::Bool(false))
            .await?;
        if world
            .is_true(&world.get(&this, "_never_reopen_after_close").await?)
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), text("_closed"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let had_stream = Val::Bool(!world.get(&this, "stream").await?.is_none());
        let file_exists = {
            let first_1 = had_stream.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "posixpath:exists",
                    Args::new([world.get(&this, "baseFilename").await?]),
                )
                .await?
            }
        };
        if world.is_true(&file_exists).await? {
            world
                .call(&this, "_reopen_if_externally_rotated", Args::default())
                .await?;
        }
        if (world.get(&this, "stream").await?.is_none())
            && (world.is_true(&had_stream).await? || !world.is_true(&file_exists).await?)
            && world
                .is_true(&world.get(&this, "_skip_write_when_dir_missing").await?)
                .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "posixpath:isdir",
                        Args::new([call(
                            world,
                            "posixpath:dirname",
                            Args::new([world.get(&this, "baseFilename").await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            world
                .set(&this, "skipped_missing_dir", Val::Bool(true))
                .await?;
            return Ok(Val::None);
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ManagedRotatingFileHandler"),
                        this.clone(),
                    ]),
                )
                .await?,
                "emit",
                Args::new([record.clone()]),
            )
            .await?;
        if !world.get(&this, "stream").await?.is_none() {
            world
                .set(&this, "_unavailable_reported", Val::Bool(false))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler.handleError`
fn managed_rotating_file_handler_handle_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let record = locals.take("record");
        let exc = Shared::of(
            item(
                world,
                &call(world, "sys:exc_info", Args::default()).await?,
                &Val::Int(1),
            )
            .await?,
        );
        if world
            .is_true(
                &call(
                    world,
                    "hermes_logging:_is_windows_concurrent_log_lock_timeout",
                    Args::new([exc.get()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_logging:_warn_windows_lock_timeout_once",
                Args::default(),
            )
            .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_logging:_is_unavailable_log_stream",
                    Args::new([exc.get()]),
                )
                .await?,
            )
            .await?
        {
            if !(world
                .is_true(&world.get(&this.get(), "_unavailable_reported").await?)
                .await?)
            {
                let new_1 = Val::Bool(true);
                world
                    .set(&this.get(), "_unavailable_reported", new_1)
                    .await?;
                call(
                    world,
                    "hermes_logging:_quietly",
                    Args::new([world.closure(
                        "hermes_logging:_ManagedRotatingFileHandler.handleError.<locals>.<lambda>",
                        &[],
                        managed_rotating_file_handler_handle_error_lambda,
                        vec![],
                        &[("exc", &exc), ("self", &this)],
                    )]),
                )
                .await?;
            }
            if !world.get(&this.get(), "stream").await?.is_none() {
                call(
                    world,
                    "hermes_logging:_quietly",
                    Args::new([world.get(&this.get(), "stream.close").await?]),
                )
                .await?;
            }
            let new_2 = Val::None;
            world.set(&this.get(), "stream", new_2).await?;
            return Ok(Val::None);
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ManagedRotatingFileHandler"),
                        this.get(),
                    ]),
                )
                .await?,
                "handleError",
                Args::new([record.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler.handleError.<locals>.<lambda>`
fn managed_rotating_file_handler_handle_error_lambda(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.shared("exc");
        let this = locals.shared("self");
        Ok(call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("hermes_logging: ");
                shown_1 += &shown(
                    world,
                    &world.get(&this.get(), "baseFilename").await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" unavailable (");
                shown_1 += &shown(world, &exc.get(), ' ', "").await?;
                shown_1.push_str("); file logging paused until it recovers");
                Val::from(shown_1)
            }])
            .with(
                "file",
                call(world, "hermes_logging:_safe_stderr", Args::default()).await?,
            ),
        )
        .await?)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler._open`
fn managed_rotating_file_handler_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let stream = world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ManagedRotatingFileHandler"),
                        this.clone(),
                    ]),
                )
                .await?,
                "_open",
                Args::default(),
            )
            .await?;
        world
            .call(&this, "_chmod_if_managed", Args::default())
            .await?;
        Ok(stream.clone())
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler.doRollover`
fn managed_rotating_file_handler_do_rollover(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut previous = Val::None;
        let mut done_1 = block(async {
            previous = call(
                world,
                "os:stat",
                Args::new([world.get(&this, "baseFilename").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    previous = Val::None;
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
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ManagedRotatingFileHandler"),
                        this.clone(),
                    ]),
                )
                .await?,
                "doRollover",
                Args::default(),
            )
            .await?;
        if !previous.is_none() {
            let mut done_3 = block(async {
if equal(world, &world.call(&call(world, "builtins:getattr", Args::new([world.look_up("os").await?, text("geteuid"), world.closure("hermes_logging:_ManagedRotatingFileHandler.doRollover.<locals>.<lambda>", &[], managed_rotating_file_handler_do_rollover_lambda, vec![], &[])])).await?, "__call__", Args::default()).await?, &Val::Int(0)).await? {
call(world, "os:chown", Args::new([world.get(&this, "baseFilename").await?, world.get(&previous, "st_uid").await?, world.get(&previous, "st_gid").await?])).await?;
}
call(world, "os:chmod", Args::new([world.get(&this, "baseFilename").await?, op(world, Op::And, &world.get(&previous, "st_mode").await?, &Val::Int(4095)).await?])).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        world
            .call(&this, "_chmod_if_managed", Args::default())
            .await?;
        world
            .call(&this, "_record_stream_stat", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_ManagedRotatingFileHandler.doRollover.<locals>.<lambda>`
fn managed_rotating_file_handler_do_rollover_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Int(-1)) })
}

/// `hermes_logging:_new_file_handler`
fn new_file_handler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let level = locals.take("level");
        let mut max_bytes = locals.take("max_bytes");
        let mut backup_count = locals.take("backup_count");
        let formatter = locals.take("formatter");
        call(
            world,
            "hermes_logging:mkdir_under_hermes_home",
            Args::new([world.get(&path, "parent").await?]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .look_up("hermes_logging:_WINDOWS_CLH_FALLBACK")
                    .await?,
            )
            .await?
        {
            let [part_1, part_2] = unpack(world, &Val::tuple([Val::Int(0), Val::Int(0)])).await?;
            max_bytes = part_1;
            backup_count = part_2;
        }
        let handler = call(
            world,
            "hermes_logging:_ManagedRotatingFileHandler",
            Args::new([call(world, "builtins:str", Args::new([path.clone()])).await?])
                .with("maxBytes", max_bytes.clone())
                .with("backupCount", backup_count.clone())
                .with("encoding", text("utf-8")),
        )
        .await?;
        world
            .call(&handler, "setLevel", Args::new([level.clone()]))
            .await?;
        world
            .call(&handler, "setFormatter", Args::new([formatter.clone()]))
            .await?;
        Ok(handler.clone())
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler.__init__`
fn profile_routing_file_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let existing = locals.take("existing");
        let profile_homes = locals.take("profile_homes");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ProfileRoutingFileHandler"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default().with("level", world.get(&existing, "level").await?),
            )
            .await?;
        let resolved = world
            .call(
                &call(
                    world,
                    "hermes_logging:Path",
                    Args::new([world.get(&existing, "baseFilename").await?]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        world
            .set(
                &this,
                "baseFilename",
                call(world, "builtins:str", Args::new([resolved.clone()])).await?,
            )
            .await?;
        world
            .set(&this, "_hermes_routed_log_path", resolved.clone())
            .await?;
        world
            .set(
                &this,
                "_default_home",
                world
                    .call(
                        &world.get(&resolved, "parent.parent").await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_profile_homes",
                set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &profile_homes).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let home = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &world
                                        .call(
                                            &call(
                                                world,
                                                "hermes_logging:Path",
                                                Args::new([home.clone()]),
                                            )
                                            .await?,
                                            "expanduser",
                                            Args::default(),
                                        )
                                        .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_1
                })
                .await?,
            )
            .await?;
        world
            .set(&this, "_filename", world.get(&resolved, "name").await?)
            .await?;
        world
            .set(
                &this,
                "_max_bytes",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([existing.clone(), text("maxBytes"), Val::Int(0)]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_backup_count",
                call(
                    world,
                    "builtins:getattr",
                    Args::new([existing.clone(), text("backupCount"), Val::Int(0)]),
                )
                .await?,
            )
            .await?;
        world
            .set(&this, "_profile_handlers", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_profile_handlers_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_router_closed", Val::Bool(false)).await?;
        world
            .set(&this, "_liveness_checked_at", NewDict::default().done())
            .await?;
        world
            .call(
                &this,
                "setFormatter",
                Args::new([world.get(&existing, "formatter").await?]),
            )
            .await?;
        let mut each_4 = Each::of(world, &world.get(&existing, "filters").await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let log_filter = thing_5;
            world
                .call(&this, "addFilter", Args::new([log_filter.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler._home_for_record`
fn profile_routing_file_handler_home_for_record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let raw_home = call(
            world,
            "builtins:getattr",
            Args::new([record.clone(), text("hermes_home"), text("")]),
        )
        .await?;
        let mut candidate = Val::None;
        let mut done_1 = block(async {
            candidate = world
                .call(
                    &world
                        .call(
                            &call(world, "hermes_logging:Path", Args::new([raw_home.clone()]))
                                .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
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
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    candidate = world.get(&this, "_default_home").await?;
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
        if (equal(world, &candidate, &world.get(&this, "_default_home").await?).await?)
            || (!contains(
                world,
                &world.get(&this, "_profile_homes").await?,
                &candidate,
            )
            .await?)
        {
            return world.get(&this, "_default_home").await;
        }
        let last = world
            .call(
                &world.get(&this, "_liveness_checked_at").await?,
                "get",
                Args::new([candidate.clone()]),
            )
            .await?;
        if last.is_none()
            || (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "hermes_logging:_monotonic", Args::default()).await?,
                    &last,
                )
                .await?,
                &world
                    .look_up("hermes_logging:_PROFILE_LIVENESS_RECHECK_S")
                    .await?,
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            if world
                .is_true(
                    &world
                        .call(&this, "_release_if_deleted", Args::new([candidate.clone()]))
                        .await?,
                )
                .await?
            {
                return world.get(&this, "_default_home").await;
            }
        }
        Ok(candidate.clone())
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler._release_if_deleted`
fn profile_routing_file_handler_release_if_deleted(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let home = locals.take("home");
        let new_1 = call(world, "hermes_logging:_monotonic", Args::default()).await?;
        put_item(
            world,
            &world.get(&this, "_liveness_checked_at").await?,
            &home,
            new_1,
        )
        .await?;
        if world
            .is_true(&world.call(&home, "is_dir", Args::default()).await?)
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_logging:named_profile_is_deleted",
                        Args::new([home.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(&this, "release_profile", Args::new([home.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler._handler_for_home`
fn profile_routing_file_handler_handler_for_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let home = locals.take("home");
        let mut handler = Val::None;
        let scope_1 = world.get(&this, "_profile_handlers_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            handler = world
                .call(
                    &world.get(&this, "_profile_handlers").await?,
                    "get",
                    Args::new([home.clone()]),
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
        if !handler.is_none() {
            return Ok(handler.clone());
        }
        let built = call(
            world,
            "hermes_logging:_new_file_handler",
            Args::new([op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("logs")).await?,
                &world.get(&this, "_filename").await?,
            )
            .await?])
            .with("level", world.get(&this, "level").await?)
            .with("max_bytes", world.get(&this, "_max_bytes").await?)
            .with("backup_count", world.get(&this, "_backup_count").await?)
            .with("formatter", world.get(&this, "formatter").await?),
        )
        .await?;
        world
            .set(
                &built,
                "_skip_write_when_dir_missing",
                Val::Bool(!equal(world, &home, &world.get(&this, "_default_home").await?).await?),
            )
            .await?;
        world
            .set(&built, "_never_reopen_after_close", Val::Bool(true))
            .await?;
        let scope_3 = world.get(&this, "_profile_handlers_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let retired = {
                let first_5 = world.get(&this, "_router_closed").await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::Bool(
                        (!equal(world, &home, &world.get(&this, "_default_home").await?).await?)
                            && (!contains(
                                world,
                                &world.get(&this, "_profile_homes").await?,
                                &home,
                            )
                            .await?),
                    )
                }
            };
            handler = if world.is_true(&retired).await? {
                Val::None
            } else {
                world
                    .call(
                        &world.get(&this, "_profile_handlers").await?,
                        "setdefault",
                        Args::new([home.clone(), built.clone()]),
                    )
                    .await?
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !is_same(&handler, &built) {
            call(
                world,
                "hermes_logging:_quietly",
                Args::new([world.get(&built, "close").await?]),
            )
            .await?;
        }
        Ok(handler.clone())
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler.handle`
fn profile_routing_file_handler_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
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
            world
                .call(&this, "emit", Args::new([record.clone()]))
                .await?;
        }
        Ok(rv.clone())
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler.emit`
fn profile_routing_file_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let mut home = world
                .call(&this, "_home_for_record", Args::new([record.clone()]))
                .await?;
            let mut handler = world
                .call(&this, "_handler_for_home", Args::new([home.clone()]))
                .await?;
            if handler.is_none()
                && (!equal(world, &home, &world.get(&this, "_default_home").await?).await?)
            {
                let [part_2, part_3] = unpack(
                    world,
                    &Val::tuple([
                        world.get(&this, "_default_home").await?,
                        world
                            .call(
                                &this,
                                "_handler_for_home",
                                Args::new([world.get(&this, "_default_home").await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
                home = part_2;
                handler = part_3;
            }
            if handler.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            if equal(world, &home, &world.get(&this, "_default_home").await?).await? {
                world
                    .call(&handler, "handle", Args::new([record.clone()]))
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let reset_hermes_home_override = world
                .look_up("hermes_constants:reset_hermes_home_override")
                .await?;
            let set_hermes_home_override = world
                .look_up("hermes_constants:set_hermes_home_override")
                .await?;
            let token = world
                .call(
                    &set_hermes_home_override,
                    "__call__",
                    Args::new([call(world, "builtins:str", Args::new([home.clone()])).await?]),
                )
                .await?;
            let done_4 = block(async {
                world
                    .call(&handler, "handle", Args::new([record.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            let end_5 = block(async {
                world
                    .call(
                        &reset_hermes_home_override,
                        "__call__",
                        Args::new([token.clone()]),
                    )
                    .await?;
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
            if world
                .is_true(&world.get(&handler, "skipped_missing_dir").await?)
                .await?
            {
                world
                    .call(&this, "_release_if_deleted", Args::new([home.clone()]))
                    .await?;
                let mut fallback = Val::None;
                if !{
                    fallback = world
                        .call(
                            &this,
                            "_handler_for_home",
                            Args::new([world.get(&this, "_default_home").await?]),
                        )
                        .await?;
                    fallback.clone()
                }
                .is_none()
                {
                    world
                        .call(&fallback, "handle", Args::new([record.clone()]))
                        .await?;
                }
            }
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

/// `hermes_logging:_ProfileRoutingFileHandler.close`
fn profile_routing_file_handler_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut handlers = Val::None;
        let scope_1 = world.get(&this, "_profile_handlers_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_router_closed", Val::Bool(true)).await?;
            handlers = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&this, "_profile_handlers").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            world
                .call(
                    &world.get(&this, "_profile_handlers").await?,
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
        let mut each_3 = Each::of(world, &handlers).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let handler = thing_4;
            call(
                world,
                "hermes_logging:_quietly",
                Args::new([world.get(&handler, "close").await?]),
            )
            .await?;
        }
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_logging:_ProfileRoutingFileHandler"),
                        this.clone(),
                    ]),
                )
                .await?,
                "close",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_ProfileRoutingFileHandler.release_profile`
fn profile_routing_file_handler_release_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let home = locals.take("home");
        let mut handler = Val::None;
        let scope_1 = world.get(&this, "_profile_handlers_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            handler = world
                .call(
                    &world.get(&this, "_profile_handlers").await?,
                    "pop",
                    Args::new([home.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_profile_homes").await?,
                    "discard",
                    Args::new([home.clone()]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_liveness_checked_at").await?,
                    "pop",
                    Args::new([home.clone(), Val::None]),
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
        if handler.is_none() {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_logging:_quietly",
            Args::new([world.get(&handler, "close").await?]),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_logging:dropped_log_record_count`
fn dropped_log_record_count(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("hermes_logging:_dropped_log_records_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world.look_up("hermes_logging:_dropped_log_records").await?,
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

/// `hermes_logging:_note_dropped_log_record`
fn note_dropped_log_record(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("hermes_logging:_dropped_log_records_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(
                world,
                "hermes_logging",
                "_dropped_log_records",
                change(
                    world,
                    Op::Add,
                    &world.look_up("hermes_logging:_dropped_log_records").await?,
                    &Val::Int(1),
                )
                .await?,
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

/// `hermes_logging:_BoundedLogQueue.put_nowait`
fn bounded_log_queue_put_nowait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        let mut dropped = Val::Bool(false);
        let scope_1 = world.get(&this, "mutex").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if is_same(
                &item_,
                &world.look_up("hermes_logging:_LISTENER_SENTINEL").await?,
            ) {
                world
                    .call(&this, "_put", Args::new([item_.clone()]))
                    .await?;
                let own_3 = this.clone();
                let new = change(
                    world,
                    Op::Add,
                    &world.get(&own_3, "unfinished_tasks").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_3, "unfinished_tasks", new).await?;
                world
                    .call(
                        &world.get(&this, "not_empty").await?,
                        "notify",
                        Args::default(),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let mut enqueued = Val::Bool(true);
            if (ordered(
                world,
                &world.get(&this, "maxsize").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?)
                && (ordered(
                    world,
                    &world.call(&this, "_qsize", Args::default()).await?,
                    &world.get(&this, "maxsize").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                dropped = Val::Bool(true);
                enqueued = world
                    .call(&this, "_drop_oldest_record_locked", Args::default())
                    .await?;
            }
            if world.is_true(&enqueued).await? {
                world
                    .call(&this, "_put", Args::new([item_.clone()]))
                    .await?;
                if !world.is_true(&dropped).await? {
                    let own_4 = this.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_4, "unfinished_tasks").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_4, "unfinished_tasks", new).await?;
                }
                world
                    .call(
                        &world.get(&this, "not_empty").await?,
                        "notify",
                        Args::default(),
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
        if world.is_true(&dropped).await? {
            call(
                world,
                "hermes_logging:_note_dropped_log_record",
                Args::default(),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_BoundedLogQueue._drop_oldest_record_locked`
fn bounded_log_queue_drop_oldest_record_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([world.get(&this, "queue").await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let index = part_3;
            let queued = part_4;
            if is_same(
                &queued,
                &world.look_up("hermes_logging:_LISTENER_SENTINEL").await?,
            ) {
                continue;
            }
            if world.is_true(&index).await? {
                world
                    .call(
                        &world.get(&this, "queue").await?,
                        "rotate",
                        Args::new([negative(world, &index).await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "queue").await?,
                    "popleft",
                    Args::default(),
                )
                .await?;
            if world.is_true(&index).await? {
                world
                    .call(
                        &world.get(&this, "queue").await?,
                        "rotate",
                        Args::new([index.clone()]),
                    )
                    .await?;
            }
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_logging:_NonFormattingQueueHandler.prepare`
fn non_formatting_queue_handler_prepare(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        call(world, "copy:copy", Args::new([record.clone()])).await
    })
}

/// `hermes_logging:_stop_queue_listener`
fn stop_queue_listener(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world.look_up("hermes_logging:_queue_listener").await?,
                    Val::None,
                ]),
            )
            .await?;
            let listener = part_3;
            put_global(world, "hermes_logging", "_queue_listener", part_4).await?;
            if !listener.is_none() {
                call(
                    world,
                    "hermes_logging:_quietly",
                    Args::new([world.get(&listener, "stop").await?]),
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

/// `hermes_logging:_start_queue_listener_locked`
fn start_queue_listener_locked(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world
            .look_up("hermes_logging:_queue_listener")
            .await?
            .is_none()
        {
            world
                .call(
                    &world.look_up("hermes_logging:_queue_listener").await?,
                    "stop",
                    Args::default(),
                )
                .await?;
        }
        let mut log_queue = world.look_up("hermes_logging:_log_queue").await?;
        if log_queue.is_none() {
            let value_1 = call(
                world,
                "hermes_logging:_BoundedLogQueue",
                Args::default().with(
                    "maxsize",
                    world.look_up("hermes_logging:_LOG_QUEUE_MAXSIZE").await?,
                ),
            )
            .await?;
            log_queue = value_1.clone();
            put_global(world, "hermes_logging", "_log_queue", value_1.clone()).await?;
        }
        put_global(
            world,
            "hermes_logging",
            "_queue_listener",
            call(
                world,
                "hermes_logging:QueueListener",
                Args::new([log_queue.clone()])
                    .all(
                        &world
                            .look_up("hermes_logging:_queued_file_handlers")
                            .await?,
                        world,
                    )
                    .await?
                    .with("respect_handler_level", Val::Bool(true)),
            )
            .await?,
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_logging:_queue_listener").await?,
                "start",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_register_queued_handler`
fn register_queued_handler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let handler = locals.take("handler");
        let scope_1 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world.look_up("hermes_logging:_log_queue").await?.is_none() {
                put_global(
                    world,
                    "hermes_logging",
                    "_log_queue",
                    call(
                        world,
                        "hermes_logging:_BoundedLogQueue",
                        Args::default().with(
                            "maxsize",
                            world.look_up("hermes_logging:_LOG_QUEUE_MAXSIZE").await?,
                        ),
                    )
                    .await?,
                )
                .await?;
                let qh = call(
                    world,
                    "hermes_logging:_NonFormattingQueueHandler",
                    Args::new([world.look_up("hermes_logging:_log_queue").await?]),
                )
                .await?;
                world.set(&qh, "_hermes_queue", Val::Bool(true)).await?;
                world
                    .call(
                        &call(world, "logging:getLogger", Args::default()).await?,
                        "addHandler",
                        Args::new([qh.clone()]),
                    )
                    .await?;
            }
            world
                .call(
                    &world
                        .look_up("hermes_logging:_queued_file_handlers")
                        .await?,
                    "append",
                    Args::new([handler.clone()]),
                )
                .await?;
            call(
                world,
                "hermes_logging:_start_queue_listener_locked",
                Args::default(),
            )
            .await?;
            if !(world
                .is_true(
                    &world
                        .look_up("hermes_logging:_queue_atexit_registered")
                        .await?,
                )
                .await?)
            {
                call(
                    world,
                    "atexit:register",
                    Args::new([world.look_up("hermes_logging:_stop_queue_listener").await?]),
                )
                .await?;
                put_global(
                    world,
                    "hermes_logging",
                    "_queue_atexit_registered",
                    Val::Bool(true),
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

/// `hermes_logging:flush_log_queue`
fn flush_log_queue(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let listener = world.look_up("hermes_logging:_queue_listener").await?;
            if !listener.is_none() {
                world.call(&listener, "stop", Args::default()).await?;
                world.call(&listener, "start", Args::default()).await?;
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

/// `hermes_logging:drain_log_queue`
fn drain_log_queue(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let listener = Shared::of(world.look_up("hermes_logging:_queue_listener").await?);
        if listener.get().is_none() {
            return Ok(Val::None);
        }
        let t = call(
            world,
            "threading:Thread",
            Args::default()
                .with(
                    "target",
                    world.closure(
                        "hermes_logging:drain_log_queue.<locals>.<lambda>",
                        &[],
                        drain_log_queue_lambda,
                        vec![],
                        &[("listener", &listener)],
                    ),
                )
                .with("name", text("hermes-log-drain"))
                .with("daemon", Val::Bool(true)),
        )
        .await?;
        world.call(&t, "start", Args::default()).await?;
        world.call(&t, "join", Args::new([timeout.clone()])).await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:drain_log_queue.<locals>.<lambda>`
fn drain_log_queue_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let listener = locals.shared("listener");
        Ok(call(
            world,
            "hermes_logging:_quietly",
            Args::new([world.get(&listener.get(), "stop").await?]),
        )
        .await?)
    })
}

/// `hermes_logging:release_profile_log_handlers`
fn release_profile_log_handlers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_home = locals.take("profile_home");
        let mut home = Val::None;
        let mut done_1 = block(async {
            home = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_logging:Path",
                                Args::new([profile_home.clone()]),
                            )
                            .await?,
                            "expanduser",
                            Args::default(),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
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
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut released = Val::None;
        let scope_3 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let listener = world.look_up("hermes_logging:_queue_listener").await?;
            if !listener.is_none() {
                world.call(&listener, "stop", Args::default()).await?;
                put_global(world, "hermes_logging", "_queue_listener", Val::None).await?;
            }
            released = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .look_up("hermes_logging:_queued_file_handlers")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let handler = thing_7;
                        if !(world
                            .is_instance(
                                &handler,
                                &world
                                    .look_up("hermes_logging:_ProfileRoutingFileHandler")
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_5.push(
                            world
                                .call(&handler, "release_profile", Args::new([home.clone()]))
                                .await?,
                        );
                    }
                    all_5
                })]),
            )
            .await?;
            if !listener.is_none() {
                call(
                    world,
                    "hermes_logging:_start_queue_listener_locked",
                    Args::default(),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(released.clone())
    })
}

/// `hermes_logging:enable_profile_log_routing`
fn enable_profile_log_routing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_homes = locals.take("profile_homes");
        let homes = list(vec![]);
        let mut resolved = Val::None;
        let mut each_1 = Each::of(world, &profile_homes).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let mut done_3 = block(async {
                resolved = world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_logging:Path",
                                    Args::new([
                                        if world
                                            .is_instance(&entry, &world.name("builtins:tuple")?)
                                            .await?
                                        {
                                            item(world, &entry, &Val::Int(1)).await?
                                        } else {
                                            entry.clone()
                                        },
                                    ]),
                                )
                                .await?,
                                "expanduser",
                                Args::default(),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                        world.name("builtins:OSError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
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
            if !contains(world, &homes, &resolved).await? {
                world
                    .call(&homes, "append", Args::new([resolved.clone()]))
                    .await?;
            }
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([homes.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let resolve_profile_policy = world.look_up("agent.redact:resolve_profile_policy").await?;
        let mut each_5 = Each::of(world, &homes).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let home = thing_6;
            world
                .call(
                    &resolve_profile_policy,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
        }
        let scope_7 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            if !(world
                .is_true(
                    &world
                        .look_up("hermes_logging:_queued_file_handlers")
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let routers = list({
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(
                    world,
                    &world
                        .look_up("hermes_logging:_queued_file_handlers")
                        .await?,
                )
                .await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let h = thing_11;
                    if !(world
                        .is_instance(
                            &h,
                            &world
                                .look_up("hermes_logging:_ProfileRoutingFileHandler")
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_9.push(h.clone());
                }
                all_9
            });
            if world.is_true(&routers).await? {
                let mut each_12 = Each::of(world, &routers).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let handler = thing_13;
                    let scope_14 = world.get(&handler, "_profile_handlers_lock").await?;
                    enter(world, &scope_14).await?;
                    let done_15 = block(async {
                        world
                            .set(
                                &handler,
                                "_profile_homes",
                                world
                                    .call(
                                        &world.get(&handler, "_profile_homes").await?,
                                        "union",
                                        Args::new([homes.clone()]),
                                    )
                                    .await?,
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_14, done_15).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                return Ok(Flow::Return(Val::Bool(true)));
            }
            let listener = world.look_up("hermes_logging:_queue_listener").await?;
            if !listener.is_none() {
                world.call(&listener, "stop", Args::default()).await?;
                put_global(world, "hermes_logging", "_queue_listener", Val::None).await?;
            }
            let replacement = list(vec![]);
            let mut each_16 = Each::of(
                world,
                &world
                    .look_up("hermes_logging:_queued_file_handlers")
                    .await?,
            )
            .await?;
            while let Some(thing_17) = each_16.next(world).await? {
                let existing = thing_17;
                if world
                    .is_instance(
                        &existing,
                        &world.look_up("hermes_logging:RotatingFileHandler").await?,
                    )
                    .await?
                {
                    world
                        .call(
                            &replacement,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_logging:_ProfileRoutingFileHandler",
                                Args::new([existing.clone(), homes.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                    call(
                        world,
                        "hermes_logging:_quietly",
                        Args::new([world.get(&existing, "close").await?]),
                    )
                    .await?;
                } else {
                    world
                        .call(&replacement, "append", Args::new([existing.clone()]))
                        .await?;
                }
            }
            let new_18 = replacement.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_logging:_queued_file_handlers")
                    .await?,
                &slice(world, Val::None, Val::None, Val::None).await?,
                new_18,
            )
            .await?;
            if !listener.is_none() {
                call(
                    world,
                    "hermes_logging:_start_queue_listener_locked",
                    Args::default(),
                )
                .await?;
            }
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_logging:_reset_queued_handlers`
fn reset_queued_handlers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_logging:_stop_queue_listener",
            Args::default(),
        )
        .await?;
        let scope_1 = world.look_up("hermes_logging:_queue_state_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let root = call(world, "logging:getLogger", Args::default()).await?;
            let mut h = Val::None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&root, "handlers").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                h = thing_4;
                if world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([h.clone(), text("_hermes_queue"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world
                        .call(&root, "removeHandler", Args::new([h.clone()]))
                        .await?;
                }
            }
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("hermes_logging:_queued_file_handlers")
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                h = thing_6;
                call(
                    world,
                    "hermes_logging:_quietly",
                    Args::new([world.get(&h, "close").await?]),
                )
                .await?;
            }
            world
                .call(
                    &world
                        .look_up("hermes_logging:_queued_file_handlers")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            put_global(world, "hermes_logging", "_log_queue", Val::None).await?;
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

/// `hermes_logging:_add_rotating_handler`
fn add_rotating_handler(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let level = locals.take("level");
        let max_bytes = locals.take("max_bytes");
        let backup_count = locals.take("backup_count");
        let formatter = locals.take("formatter");
        let log_filter = locals.take("log_filter");
        let resolved = world.call(&path, "resolve", Args::default()).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_logging:_queued_file_handlers")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let existing = thing_2;
            if (equal(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([existing.clone(), text("_hermes_routed_log_path"), Val::None]),
                )
                .await?,
                &resolved,
            )
            .await?)
                || (world
                    .is_instance(
                        &existing,
                        &world.look_up("hermes_logging:RotatingFileHandler").await?,
                    )
                    .await?
                    && (equal(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_logging:Path",
                                    Args::new([call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            existing.clone(),
                                            text("baseFilename"),
                                            text(""),
                                        ]),
                                    )
                                    .await?]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &resolved,
                    )
                    .await?))
            {
                return Ok(Val::None);
            }
            if world
                .is_instance(
                    &existing,
                    &world
                        .look_up("hermes_logging:_ProfileRoutingFileHandler")
                        .await?,
                )
                .await?
                && (equal(
                    world,
                    &world.get(&existing, "_filename").await?,
                    &world.get(&resolved, "name").await?,
                )
                .await?)
                && ((equal(
                    world,
                    &world.get(&resolved, "parent.parent").await?,
                    &world.get(&existing, "_default_home").await?,
                )
                .await?)
                    || (contains(
                        world,
                        &world.get(&existing, "_profile_homes").await?,
                        &world.get(&resolved, "parent.parent").await?,
                    )
                    .await?))
            {
                return Ok(Val::None);
            }
        }
        let mut handler = call(
            world,
            "hermes_logging:_new_file_handler",
            Args::new([path.clone()])
                .with("level", level.clone())
                .with("max_bytes", max_bytes.clone())
                .with("backup_count", backup_count.clone())
                .with("formatter", formatter.clone()),
        )
        .await?;
        if !log_filter.is_none() {
            world
                .call(&handler, "addFilter", Args::new([log_filter.clone()]))
                .await?;
        }
        let routers = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world
                    .look_up("hermes_logging:_queued_file_handlers")
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let h = thing_5;
                if !(world
                    .is_instance(
                        &h,
                        &world
                            .look_up("hermes_logging:_ProfileRoutingFileHandler")
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_3.push(h.clone());
            }
            all_3
        });
        if world.is_true(&routers).await? {
            let homes = call(world, "builtins:set", Args::default()).await?;
            let mut each_6 = Each::of(world, &routers).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let router = thing_7;
                world
                    .call(
                        &homes,
                        "add",
                        Args::new([world.get(&router, "_default_home").await?]),
                    )
                    .await?;
                world
                    .call(
                        &homes,
                        "update",
                        Args::new([world.get(&router, "_profile_homes").await?]),
                    )
                    .await?;
            }
            let routed = call(
                world,
                "hermes_logging:_ProfileRoutingFileHandler",
                Args::new([
                    handler.clone(),
                    call(world, "builtins:sorted", Args::new([homes.clone()])).await?,
                ]),
            )
            .await?;
            call(
                world,
                "hermes_logging:_quietly",
                Args::new([world.get(&handler, "close").await?]),
            )
            .await?;
            handler = routed.clone();
        }
        call(
            world,
            "hermes_logging:_register_queued_handler",
            Args::new([handler.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_logging:_read_logging_config`
fn read_logging_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let mut cfg = Val::None;
            let mut done_2 = block(async {
                let load_user_config_effective = world
                    .look_up("hermes_cli.config_effective:load_user_config_effective")
                    .await?;
                cfg = world
                    .call(
                        &load_user_config_effective,
                        "__call__",
                        Args::new([
                            call(world, "hermes_logging:get_config_path", Args::default()).await?,
                        ]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
                        let config_exists = world
                            .look_up("hermes_cli.config_backend:config_exists")
                            .await?;
                        let read_config_doc = world
                            .look_up("hermes_cli.config_backend:read_config_doc")
                            .await?;
                        let config_path =
                            call(world, "hermes_logging:get_config_path", Args::default()).await?;
                        cfg = if world
                            .is_true(
                                &world
                                    .call(
                                        &config_exists,
                                        "__call__",
                                        Args::new([config_path.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                        {
                            {
                                let first_4 = world
                                    .call(
                                        &read_config_doc,
                                        "__call__",
                                        Args::new([config_path.clone()]),
                                    )
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    NewDict::default().done()
                                }
                            }
                        } else {
                            NewDict::default().done()
                        };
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
            if !world.is_true(&cfg).await? {
                return Ok(Flow::Return(Val::tuple([Val::None, Val::None, Val::None])));
            }
            let log_cfg = world
                .call(
                    &cfg,
                    "get",
                    Args::new([text("logging"), NewDict::default().done()]),
                )
                .await?;
            if world
                .is_instance(&log_cfg, &world.name("builtins:dict")?)
                .await?
            {
                return Ok(Flow::Return(Val::tuple([
                    world
                        .call(&log_cfg, "get", Args::new([text("level")]))
                        .await?,
                    world
                        .call(&log_cfg, "get", Args::new([text("max_size_mb")]))
                        .await?,
                    world
                        .call(&log_cfg, "get", Args::new([text("backup_count")]))
                        .await?,
                ])));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([Val::None, Val::None, Val::None]))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_logging:_portalocker_probe", portalocker_probe),
    code!(
        "hermes_logging:_line_buffer_piped_stdout",
        line_buffer_piped_stdout
    ),
    code!("hermes_logging:_safe_stderr", safe_stderr),
    code!(
        "hermes_logging:_RedactingStdio.__init__",
        redacting_stdio_init
    ),
    code!(
        "hermes_logging:_RedactingStdio.write",
        redacting_stdio_write
    ),
    code!(
        "hermes_logging:_RedactingStdio.__getattr__",
        redacting_stdio_getattr
    ),
    code!(
        "hermes_logging:redact_detached_stdio",
        redact_detached_stdio
    ),
    code!(
        "hermes_logging:_is_windows_concurrent_log_lock_timeout",
        is_windows_concurrent_log_lock_timeout
    ),
    code!(
        "hermes_logging:_warn_windows_lock_timeout_once",
        warn_windows_lock_timeout_once
    ),
    code!(
        "hermes_logging:_is_unavailable_log_stream",
        is_unavailable_log_stream
    ),
    code!("hermes_logging:_quiet_noisy_loggers", quiet_noisy_loggers),
    code!("hermes_logging:set_session_context", set_session_context),
    code!(
        "hermes_logging:clear_session_context",
        clear_session_context
    ),
    code!(
        "hermes_logging:_install_session_record_factory",
        install_session_record_factory
    ),
    code!(
        "hermes_logging:_install_session_record_factory.<locals>._session_record_factory",
        install_session_record_factory_session_record_factory
    ),
    code!(
        "hermes_logging:canonical_logger_name",
        canonical_logger_name
    ),
    code!("hermes_logging:display_record", display_record),
    code!(
        "hermes_logging:DisplayNameFormatter.formatMessage",
        display_name_formatter_format_message
    ),
    code!(
        "hermes_logging:_ComponentFilter.__init__",
        component_filter_init
    ),
    code!(
        "hermes_logging:_ComponentFilter.filter",
        component_filter_filter
    ),
    code!("hermes_logging:_known_log_homes", known_log_homes),
    code!("hermes_logging:_adopt_secondary_home", adopt_secondary_home),
    code!("hermes_logging:setup_logging", setup_logging),
    code!(
        "hermes_logging:setup_verbose_logging",
        setup_verbose_logging
    ),
    code!("hermes_logging:_quietly", quietly),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler.__init__",
        managed_rotating_file_handler_init
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler._chmod_if_managed",
        managed_rotating_file_handler_chmod_if_managed
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler._record_stream_stat",
        managed_rotating_file_handler_record_stream_stat
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler._reopen_stream",
        managed_rotating_file_handler_reopen_stream
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler._reopen_if_externally_rotated",
        managed_rotating_file_handler_reopen_if_externally_rotated
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler.emit",
        managed_rotating_file_handler_emit
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler.handleError",
        managed_rotating_file_handler_handle_error
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler._open",
        managed_rotating_file_handler_open
    ),
    code!(
        "hermes_logging:_ManagedRotatingFileHandler.doRollover",
        managed_rotating_file_handler_do_rollover
    ),
    code!("hermes_logging:_new_file_handler", new_file_handler),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler.__init__",
        profile_routing_file_handler_init
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler._home_for_record",
        profile_routing_file_handler_home_for_record
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler._release_if_deleted",
        profile_routing_file_handler_release_if_deleted
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler._handler_for_home",
        profile_routing_file_handler_handler_for_home
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler.handle",
        profile_routing_file_handler_handle
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler.emit",
        profile_routing_file_handler_emit
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler.close",
        profile_routing_file_handler_close
    ),
    code!(
        "hermes_logging:_ProfileRoutingFileHandler.release_profile",
        profile_routing_file_handler_release_profile
    ),
    code!(
        "hermes_logging:dropped_log_record_count",
        dropped_log_record_count
    ),
    code!(
        "hermes_logging:_note_dropped_log_record",
        note_dropped_log_record
    ),
    code!(
        "hermes_logging:_BoundedLogQueue.put_nowait",
        bounded_log_queue_put_nowait
    ),
    code!(
        "hermes_logging:_BoundedLogQueue._drop_oldest_record_locked",
        bounded_log_queue_drop_oldest_record_locked
    ),
    code!(
        "hermes_logging:_NonFormattingQueueHandler.prepare",
        non_formatting_queue_handler_prepare
    ),
    code!("hermes_logging:_stop_queue_listener", stop_queue_listener),
    code!(
        "hermes_logging:_start_queue_listener_locked",
        start_queue_listener_locked
    ),
    code!(
        "hermes_logging:_register_queued_handler",
        register_queued_handler
    ),
    code!("hermes_logging:flush_log_queue", flush_log_queue),
    code!("hermes_logging:drain_log_queue", drain_log_queue),
    code!(
        "hermes_logging:release_profile_log_handlers",
        release_profile_log_handlers
    ),
    code!(
        "hermes_logging:enable_profile_log_routing",
        enable_profile_log_routing
    ),
    code!(
        "hermes_logging:_reset_queued_handlers",
        reset_queued_handlers
    ),
    code!("hermes_logging:_add_rotating_handler", add_rotating_handler),
    code!("hermes_logging:_read_logging_config", read_logging_config),
];
