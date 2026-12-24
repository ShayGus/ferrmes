//! `hermes_cli.active_sessions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.active_sessions:coerce_max_concurrent_sessions`
fn coerce_max_concurrent_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let key = locals.take("key");
        if value.is_none() {
            return Ok(Val::None);
        }
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            if world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
                || (world
                    .is_instance(&value, &world.name("builtins:float")?)
                    .await?
                    && !(world
                        .is_true(&world.call(&value, "is_integer", Args::default()).await?)
                        .await?))
            {
                return Err(raised(
                    world,
                    &call(world, "builtins:ValueError", Args::new([value.clone()])).await?,
                )
                .await);
            }
            parsed = if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                call(
                    world,
                    "builtins:int",
                    Args::new([
                        world.call(&value, "strip", Args::default()).await?,
                        Val::Int(10),
                    ]),
                )
                .await?
            } else {
                call(world, "builtins:int", Args::new([value.clone()])).await?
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
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
world.call(&world.look_up("hermes_cli.active_sessions:logger").await?, "warning", Args::new([text("Ignoring invalid %s=%r (expected a positive integer; 0/null disables)"), key.clone(), value.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &parsed, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                parsed.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.active_sessions:resolve_max_concurrent_sessions`
fn resolve_max_concurrent_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let mut raw = Val::None;
        let mut key = text("max_concurrent_sessions");
        if world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?
        {
            if contains(world, &config, &text("max_concurrent_sessions")).await? {
                raw = world
                    .call(&config, "get", Args::new([text("max_concurrent_sessions")]))
                    .await?;
            } else {
                let gateway_cfg = world
                    .call(&config, "get", Args::new([text("gateway")]))
                    .await?;
                if world
                    .is_instance(&gateway_cfg, &world.name("builtins:dict")?)
                    .await?
                {
                    raw = world
                        .call(
                            &gateway_cfg,
                            "get",
                            Args::new([text("max_concurrent_sessions")]),
                        )
                        .await?;
                    key = text("gateway.max_concurrent_sessions");
                }
            }
        } else {
            raw = call(
                world,
                "builtins:getattr",
                Args::new([config.clone(), text("max_concurrent_sessions"), Val::None]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.active_sessions:coerce_max_concurrent_sessions",
            Args::new([raw.clone()]).with("key", key.clone()),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:format_age`
fn format_age(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seconds = locals.take("seconds");
        let mut minutes = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                call(
                    world,
                    "builtins:int",
                    Args::new([op(world, Op::Floor, &seconds, &Val::Int(60)).await?]),
                )
                .await?,
            ]),
        )
        .await?;
        if ordered(world, &minutes, &Val::Int(60), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &minutes, ' ', "").await?;
                shown_1.push_str("m");
                Val::from(shown_1)
            });
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "builtins:divmod",
                Args::new([minutes.clone(), Val::Int(60)]),
            )
            .await?,
        )
        .await?;
        let hours = part_2;
        minutes = part_3;
        Ok(if !world.is_true(&minutes).await? {
            {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &hours, ' ', "").await?;
                shown_4.push_str("h");
                Val::from(shown_4)
            }
        } else {
            {
                let mut shown_5 = String::new();
                shown_5 += &shown(world, &hours, ' ', "").await?;
                shown_5.push_str("h");
                shown_5 += &shown(world, &minutes, ' ', "").await?;
                shown_5.push_str("m");
                Val::from(shown_5)
            }
        })
    })
}

/// `hermes_cli.active_sessions:summarize_holders`
fn summarize_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        if !world.is_true(&entries).await? {
            return Ok(text(""));
        }
        let counts = call(
            world,
            "collections:Counter",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &entries).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let e = thing_3;
                    all_1.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 =
                                    world.call(&e, "get", Args::new([text("surface")])).await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("unknown")
                                }
                            }]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await?;
        let mut held = world.call(&text(", "), "join", Args::new([list({ let mut all_5 = Vec::new();
let mut each_6 = Each::of(world, &call(world, "builtins:sorted", Args::new([world.call(&counts, "items", Args::default()).await?]).with("key", world.closure("hermes_cli.active_sessions:summarize_holders.<locals>.<lambda>", &[], summarize_holders_lambda, vec![Param { name: "kv", kind: "", default: None }], &[]))).await?).await?;
while let Some(thing_7) = each_6.next(world).await? {
let [part_8, part_9] = unpack(world, &thing_7).await?;
let surface = part_8;
let n = part_9;
all_5.push(if ordered(world, &n, &Val::Int(1), std::cmp::Ordering::is_gt).await? { { let mut shown_10 = String::new();
shown_10 += &shown(world, &surface, ' ', "").await?;
shown_10.push_str(" x");
shown_10 += &shown(world, &n, ' ', "").await?;
Val::from(shown_10) } } else { surface.clone() });
}
all_5 })])).await?;
        let started = list({
            let mut all_11 = Vec::new();
            let mut each_12 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_14 = Vec::new();
                        let mut each_15 = Each::of(world, &entries).await?;
                        while let Some(thing_16) = each_15.next(world).await? {
                            let e = thing_16;
                            all_14.push(
                                call(
                                    world,
                                    "hermes_cli.active_sessions:_optional_float",
                                    Args::new([world
                                        .call(&e, "get", Args::new([text("started_at")]))
                                        .await?]),
                                )
                                .await?,
                            );
                        }
                        all_14
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let t = thing_13;
                if !world.is_true(&t).await? {
                    continue;
                }
                all_11.push(t.clone());
            }
            all_11
        });
        if world.is_true(&started).await? {
            held = change(world, Op::Add, &held, &{
                let mut shown_17 = String::new();
                shown_17.push_str(", oldest ");
                shown_17 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.active_sessions:format_age",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &call(world, "time:time", Args::default()).await?,
                            &call(world, "builtins:min", Args::new([started.clone()])).await?,
                        )
                        .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_17.push_str(" ago");
                Val::from(shown_17)
            })
            .await?;
        }
        Ok(held.clone())
    })
}

/// `hermes_cli.active_sessions:summarize_holders.<locals>.<lambda>`
fn summarize_holders_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kv = locals.take("kv");
        Ok(Val::tuple([
            negative(world, &item(world, &kv, &Val::Int(1)).await?).await?,
            item(world, &kv, &Val::Int(0)).await?,
        ]))
    })
}

/// `hermes_cli.active_sessions:active_session_limit_message`
fn active_session_limit_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let active_count = locals.take("active_count");
        let max_sessions = locals.take("max_sessions");
        let entries = locals.take("entries");
        let held = call(
            world,
            "hermes_cli.active_sessions:summarize_holders",
            Args::new([{
                let first_1 = entries.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![])
                }
            }]),
        )
        .await?;
        let detail = if world.is_true(&held).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str(" Held by: ");
                shown_2 += &shown(world, &held, ' ', "").await?;
                shown_2.push_str(".");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("Hermes is at the active session limit (");
            shown_3 += &shown(world, &active_count, ' ', "").await?;
            shown_3.push_str("/");
            shown_3 += &shown(world, &max_sessions, ' ', "").await?;
            shown_3.push_str(").");
            shown_3 += &shown(world, &detail, ' ', "").await?;
            shown_3.push_str(" Try again when another session finishes.");
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.active_sessions:ActiveSessionRefusal.__new__`
fn active_session_refusal_new(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let message = locals.take("message");
        let reason = locals.take("reason");
        let obj = world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.active_sessions:ActiveSessionRefusal"),
                        cls.clone(),
                    ]),
                )
                .await?,
                "__new__",
                Args::new([cls.clone(), message.clone()]),
            )
            .await?;
        world.set(&obj, "reason", reason.clone()).await?;
        Ok(obj.clone())
    })
}

/// `hermes_cli.active_sessions:ActiveSessionRefusal.__getnewargs_ex__`
fn active_session_refusal_getnewargs_ex(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::tuple([
            Val::tuple([
                call(world, "builtins:str", Args::new([this.clone()])).await?,
                world.get(&this, "reason").await?,
            ]),
            NewDict::default().done(),
        ]))
    })
}

/// `hermes_cli.active_sessions:format_refusal_stderr`
fn format_refusal_stderr(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let reason = call(
            world,
            "builtins:getattr",
            Args::new([message.clone(), text("reason"), text("")]),
        )
        .await?;
        Ok(if world.is_true(&reason).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("hermes-refusal-reason: ");
                shown_1 += &shown(world, &reason, ' ', "").await?;
                shown_1.push_str("\n");
                shown_1 += &shown(world, &message, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            call(world, "builtins:str", Args::new([message.clone()])).await?
        })
    })
}

/// `hermes_cli.active_sessions:_is_same_writer`
fn is_same_writer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let metadata = locals.take("metadata");
        let mut done_1 = block(async {
            if !equal(
                world,
                &call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_2 = world.call(&entry, "get", Args::new([text("pid")])).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::Int(-1)
                        }
                    }]),
                )
                .await?,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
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
        let existing_live = call(
            world,
            "builtins:str",
            Args::new([{
                let first_4 = world
                    .call(
                        &{
                            let first_5 = world
                                .call(&entry, "get", Args::new([text("metadata")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("live_session_id")]),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let incoming_live = call(
            world,
            "builtins:str",
            Args::new([{
                let first_6 = world
                    .call(
                        &{
                            let first_7 = metadata.clone();
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("live_session_id")]),
                    )
                    .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        Ok({
            let first_8 = call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_9 = existing_live.clone();
                    if world.is_true(&first_9).await? {
                        incoming_live.clone()
                    } else {
                        first_9
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_8).await? {
                Val::Bool(equal(world, &existing_live, &incoming_live).await?)
            } else {
                first_8
            }
        })
    })
}

/// `hermes_cli.active_sessions:session_owner_details`
fn session_owner_details(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let entry = locals.take("entry");
        let surface = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&entry, "get", Args::new([text("surface")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("another surface")
                }
            }]),
        )
        .await?;
        let started = call(
            world,
            "hermes_cli.active_sessions:_optional_float",
            Args::new([world
                .call(&entry, "get", Args::new([text("started_at")]))
                .await?]),
        )
        .await?;
        let age = if world.is_true(&started).await? {
            {
                let mut shown_2 = String::new();
                shown_2.push_str(" ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.active_sessions:format_age",
                        Args::new([op(
                            world,
                            Op::Sub,
                            &call(world, "time:time", Args::default()).await?,
                            &started,
                        )
                        .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(" ago");
                Val::from(shown_2)
            }
        } else {
            text("")
        };
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("Details: session ");
            shown_3 += &shown(world, &session_id, ' ', "").await?;
            shown_3.push_str(" opened by ");
            shown_3 += &shown(world, &surface, ' ', "").await?;
            shown_3 += &shown(world, &age, ' ', "").await?;
            shown_3.push_str(".");
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.active_sessions:is_authority_lease`
fn is_authority_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let metadata = world
            .call(&entry, "get", Args::new([text("metadata")]))
            .await?;
        Ok({
            let first_2 = Val::Bool(matches!(
                world
                    .call(&entry, "get", Args::new([text("track_liveness")]))
                    .await?,
                Val::Bool(true)
            ));
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        world
                            .is_instance(&metadata, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(
                                        &metadata,
                                        "get",
                                        Args::new([world
                                            .look_up(
                                                "hermes_cli.active_sessions:AUTHORITY_LEASE_KEY",
                                            )
                                            .await?]),
                                    )
                                    .await?,
                                &Val::Int(1),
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

/// `hermes_cli.active_sessions:lease_holder_facts`
fn lease_holder_facts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let surface = item(
            world,
            &world
                .call(
                    &text(""),
                    "join",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = world
                                        .call(&entry, "get", Args::new([text("surface")]))
                                        .await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let ch = thing_3;
                            if !(world
                                .is_true(&world.call(&ch, "isprintable", Args::default()).await?)
                                .await?)
                            {
                                continue;
                            }
                            all_1.push(ch.clone());
                        }
                        all_1
                    })]),
                )
                .await?,
            &slice(world, Val::None, Val::Int(40), Val::None).await?,
        )
        .await?;
        let facts = {
            let new_5 = NewDict::default();
            new_5.put(text("surface"), {
                let first_6 = surface.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    text("unknown")
                }
            });
            new_5.put(
                text("pid"),
                call(
                    world,
                    "hermes_cli.active_sessions:_registry_pid",
                    Args::new([world.call(&entry, "get", Args::new([text("pid")])).await?]),
                )
                .await?,
            );
            new_5.done()
        };
        let started = call(
            world,
            "hermes_cli.active_sessions:_optional_float",
            Args::new([world
                .call(&entry, "get", Args::new([text("started_at")]))
                .await?]),
        )
        .await?;
        if world.is_true(&started).await? {
            put_item(
                world,
                &facts,
                &text("age_minutes"),
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(
                            world,
                            "builtins:int",
                            Args::new([op(
                                world,
                                Op::Floor,
                                &op(
                                    world,
                                    Op::Sub,
                                    &call(world, "time:time", Args::default()).await?,
                                    &started,
                                )
                                .await?,
                                &Val::Int(60),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        }
        Ok(facts.clone())
    })
}

/// `hermes_cli.active_sessions:session_already_owned_message`
fn session_already_owned_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let entry = locals.take("entry");
        op(world, Op::Add, &text("This chat is open in another Hermes window/terminal. Use it there, or start a new chat here.\n"), &call(world, "hermes_cli.active_sessions:session_owner_details", Args::new([session_id.clone(), entry.clone()])).await?).await
    })
}

/// `hermes_cli.active_sessions:_registry_home`
fn registry_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry_home = locals.take("registry_home");
        Ok(if !registry_home.is_none() {
            call(
                world,
                "hermes_cli.active_sessions:Path",
                Args::new([registry_home.clone()]),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.active_sessions:Path",
                Args::new([call(
                    world,
                    "hermes_cli.active_sessions:get_hermes_home",
                    Args::default(),
                )
                .await?]),
            )
            .await?
        })
    })
}

/// `hermes_cli.active_sessions:_state_path`
fn state_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry_home = locals.take("registry_home");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.active_sessions:_registry_home",
                    Args::new([registry_home.clone()]),
                )
                .await?,
                &text("runtime"),
            )
            .await?,
            &text("active_sessions.json"),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:_lock_path`
fn lock_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry_home = locals.take("registry_home");
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &call(
                    world,
                    "hermes_cli.active_sessions:_registry_home",
                    Args::new([registry_home.clone()]),
                )
                .await?,
                &text("runtime"),
            )
            .await?,
            &text("active_sessions.lock"),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:_lease_paths`
fn lease_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        let registry_home = locals.take("registry_home");
        if !lease.is_none()
            && (!world.get(&lease, "state_path").await?.is_none())
            && (!world.get(&lease, "lock_path").await?.is_none())
        {
            return Ok(Val::tuple([
                world.get(&lease, "state_path").await?,
                world.get(&lease, "lock_path").await?,
            ]));
        }
        let home = call(
            world,
            "hermes_cli.active_sessions:_registry_home",
            Args::new([registry_home.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("runtime")).await?,
                &text("active_sessions.json"),
            )
            .await?,
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &home, &text("runtime")).await?,
                &text("active_sessions.lock"),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.active_sessions:_flock`
fn flock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fh = locals.take("fh");
        let lock = locals.take("lock");
        let timeout = locals.take("timeout");
        if world.is_true(&lock).await? && !timeout.is_none() {
            let lock_fd = world.look_up("pm.filesystem:lock_fd").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &lock_fd,
                            "__call__",
                            Args::new([world.call(&fh, "fileno", Args::default()).await?])
                                .with("wait", Val::Bool(true))
                                .with("timeout", timeout.clone()),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:BlockingIOError",
                        Args::new([world.look_up("errno:EWOULDBLOCK").await?, {
                            let mut shown_1 = String::new();
                            shown_1.push_str("file lock still held after ");
                            shown_1 += &shown(world, &timeout, ' ', "").await?;
                            shown_1.push_str("s");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            let msvcrt = world.look_up("msvcrt").await?;
            world.call(&fh, "seek", Args::new([Val::Int(0)])).await?;
            world
                .call(
                    &msvcrt,
                    "locking",
                    Args::new([
                        world.call(&fh, "fileno", Args::default()).await?,
                        if world.is_true(&lock).await? {
                            world.get(&msvcrt, "LK_LOCK").await?
                        } else {
                            world.get(&msvcrt, "LK_UNLCK").await?
                        },
                        Val::Int(1),
                    ]),
                )
                .await?;
        } else {
            let fcntl = world.look_up("fcntl").await?;
            world
                .call(
                    &fcntl,
                    "flock",
                    Args::new([
                        world.call(&fh, "fileno", Args::default()).await?,
                        if world.is_true(&lock).await? {
                            world.get(&fcntl, "LOCK_EX").await?
                        } else {
                            world.get(&fcntl, "LOCK_UN").await?
                        },
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_FileLock.__init__`
fn file_lock_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let timeout = locals.take("timeout");
        world.set(&this, "path", path.clone()).await?;
        world.set(&this, "timeout", timeout.clone()).await?;
        world.set(&this, "_fh", Val::None).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_FileLock.__enter__`
fn file_lock_enter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "path.parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        world
            .set(
                &this,
                "_fh",
                call(
                    world,
                    "builtins:open",
                    Args::new([world.get(&this, "path").await?, text("a+b")]),
                )
                .await?,
            )
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.active_sessions:_flock",
                Args::new([world.get(&this, "_fh").await?])
                    .with("lock", Val::Bool(true))
                    .with("timeout", world.get(&this, "timeout").await?),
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
                        .call(&world.get(&this, "_fh").await?, "close", Args::default())
                        .await?;
                    world.set(&this, "_fh", Val::None).await?;
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("file lock unavailable: ");
                                shown_3 += &shown(world, &world.get(&this, "path").await?, ' ', "")
                                    .await?;
                                Val::from(shown_3)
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
        Ok(this.clone())
    })
}

/// `hermes_cli.active_sessions:_FileLock.__exit__`
fn file_lock_exit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([world.get(&this, "_fh").await?, Val::None]),
        )
        .await?;
        let fh = part_1;
        world.set(&this, "_fh", part_2).await?;
        if !fh.is_none() {
            let scope_3 = call(
                world,
                "hermes_cli.active_sessions:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                call(
                    world,
                    "hermes_cli.active_sessions:_flock",
                    Args::new([fh.clone()]).with("lock", Val::Bool(false)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world.call(&fh, "close", Args::default()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_read_entries`
fn read_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.shared("path");
        let strict = locals.take("strict");
        let invalid = world.closure(
            "hermes_cli.active_sessions:_read_entries.<locals>.invalid",
            &[],
            read_entries_invalid,
            vec![Param {
                name: "what",
                kind: "",
                default: None,
            }],
            &[("path", &path)],
        );
        let mut data = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(
                world,
                "builtins:open",
                Args::new([path.get(), text("r")]).with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let fh = entered_4;
                data = call(world, "json:load", Args::new([fh.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            } else if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_5.clone());
                done_1 = block(async {
                    if world.is_true(&strict).await? {
                        return Err(raised_from(
                            world,
                            &world
                                .call(&invalid, "__call__", Args::new([text("unreadable")]))
                                .await?,
                            &exc,
                        )
                        .await);
                    }
                    world
                        .call(
                            &world.look_up("hermes_cli.active_sessions:logger").await?,
                            "warning",
                            Args::new([
                                text("Ignoring corrupt active session registry at %s"),
                                path.get(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.active_sessions:_strip_other_access",
            Args::new([path.get()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.active_sessions:_strip_other_access",
            Args::new([world.get(&path.get(), "parent").await?]),
        )
        .await?;
        let entries = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&data, "get", Args::new([text("entries")]))
                .await?
        } else {
            data.clone()
        };
        if !(world
            .is_instance(&entries, &world.name("builtins:list")?)
            .await?)
        {
            if world.is_true(&strict).await? {
                return Err(raised(
                    world,
                    &world
                        .call(&invalid, "__call__", Args::new([text("has invalid shape")]))
                        .await?,
                )
                .await);
            }
            return Ok(list(vec![]));
        }
        let valid = list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &entries).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let entry_2 = thing_8;
                if !(world
                    .is_instance(&entry_2, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                all_6.push(entry_2.clone());
            }
            all_6
        });
        if !world.is_true(&strict).await? {
            return call(
                world,
                "hermes_cli.active_sessions:_without_queued_releases",
                Args::new([path.get(), valid.clone()]),
            )
            .await;
        }
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([valid.clone()])).await?,
            &call(world, "builtins:len", Args::new([entries.clone()])).await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &invalid,
                        "__call__",
                        Args::new([text("contains invalid entries")]),
                    )
                    .await?,
            )
            .await);
        }
        let seen_leases = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let entry = Shared::of(Val::None);
        let lease_id = Shared::of(Val::None);
        let mut bad = Val::None;
        let mut what = Val::None;
        let mut each_9 = Each::of(world, &valid).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            entry.set(thing_10);
            lease_id.set(
                world
                    .call(&entry.get(), "get", Args::new([text("lease_id")]))
                    .await?,
            );
            let mut each_11 = Each::of(
                world,
                &Val::tuple([
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda,
                            vec![],
                            &[("lease_id", &lease_id)],
                        ),
                        text("an invalid lease id"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_2,
                            vec![],
                            &[("lease_id", &lease_id), ("seen_leases", &seen_leases)],
                        ),
                        text("a duplicate lease id"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_3,
                            vec![],
                            &[("entry", &entry)],
                        ),
                        text("an invalid session id"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_4,
                            vec![],
                            &[("entry", &entry)],
                        ),
                        text("an invalid pid"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_5,
                            vec![],
                            &[("entry", &entry)],
                        ),
                        text("an invalid surface"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_6,
                            vec![],
                            &[("entry", &entry)],
                        ),
                        text("an invalid liveness marker"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_7,
                            vec![],
                            &[("entry", &entry)],
                        ),
                        text("invalid metadata"),
                    ]),
                    Val::tuple([
                        world.closure(
                            "hermes_cli.active_sessions:_read_entries.<locals>.<lambda>",
                            &[],
                            read_entries_lambda_8,
                            vec![],
                            &[("entry", &entry)],
                        ),
                        text("an invalid process start time"),
                    ]),
                ]),
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                bad = part_13;
                what = part_14;
                if world
                    .is_true(&world.call(&bad, "__call__", Args::default()).await?)
                    .await?
                {
                    return Err(raised(
                        world,
                        &world
                            .call(
                                &invalid,
                                "__call__",
                                Args::new([{
                                    let mut shown_15 = String::new();
                                    shown_15.push_str("contains ");
                                    shown_15 += &shown(world, &what, ' ', "").await?;
                                    Val::from(shown_15)
                                }]),
                            )
                            .await?,
                    )
                    .await);
                }
            }
            world
                .call(&seen_leases.get(), "add", Args::new([lease_id.get()]))
                .await?;
        }
        call(
            world,
            "hermes_cli.active_sessions:_without_queued_releases",
            Args::new([path.get(), valid.clone()]),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.invalid`
fn read_entries_invalid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let what = locals.take("what");
        let path = locals.shared("path");
        call(
            world,
            "hermes_cli.active_sessions:ActiveSessionRegistryError",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("active session registry ");
                shown_1 += &shown(world, &what, ' ', "").await?;
                shown_1.push_str(": ");
                shown_1 += &shown(world, &path.get(), ' ', "").await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease_id = locals.shared("lease_id");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.active_sessions:_nonblank_str",
                        Args::new([lease_id.get()]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease_id = locals.shared("lease_id");
        let seen_leases = locals.shared("seen_leases");
        Ok(Val::Bool(
            contains(world, &seen_leases.get(), &lease_id.get()).await?,
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.active_sessions:_nonblank_str",
                        Args::new([world
                            .call(&entry.get(), "get", Args::new([text("session_id")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "hermes_cli.active_sessions:_registry_pid",
                    Args::new([world
                        .call(&entry.get(), "get", Args::new([text("pid")]))
                        .await?]),
                )
                .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_le,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.active_sessions:_optional_isinstance",
                        Args::new([
                            world
                                .call(&entry.get(), "get", Args::new([text("surface")]))
                                .await?,
                            world.name("builtins:str")?,
                        ]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.active_sessions:_optional_isinstance",
                        Args::new([
                            world
                                .call(&entry.get(), "get", Args::new([text("track_liveness")]))
                                .await?,
                            world.name("builtins:bool")?,
                        ]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.active_sessions:_optional_isinstance",
                        Args::new([
                            world
                                .call(&entry.get(), "get", Args::new([text("metadata")]))
                                .await?,
                            world.name("builtins:dict")?,
                        ]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.active_sessions:_read_entries.<locals>.<lambda>`
fn read_entries_lambda_8(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        Ok(Val::Bool(
            !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.active_sessions:_valid_process_start",
                        Args::new([world
                            .call(&entry.get(), "get", Args::new([text("process_start_time")]))
                            .await?]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.active_sessions:_registry_key`
fn registry_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        call(
            world,
            "posixpath:normcase",
            Args::new([call(world, "posixpath:realpath", Args::new([path.clone()])).await?]),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:mark_release_queued`
fn mark_release_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        if !(world
            .is_instance(
                &lease,
                &world
                    .look_up("hermes_cli.active_sessions:ActiveSessionLease")
                    .await?,
            )
            .await?)
            || !(world.is_true(&world.get(&lease, "enabled").await?).await?)
            || world.is_true(&world.get(&lease, "released").await?).await?
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::new([lease.clone()]),
            )
            .await?,
        )
        .await?;
        let state_path = part_1;
        let _unused = part_2;
        let scope_3 = world
            .look_up("hermes_cli.active_sessions:_queued_releases_lock")
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world
                .call(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.active_sessions:_queued_releases")
                                .await?,
                            "setdefault",
                            Args::new([
                                call(
                                    world,
                                    "hermes_cli.active_sessions:_registry_key",
                                    Args::new([state_path.clone()]),
                                )
                                .await?,
                                call(world, "builtins:set", Args::default()).await?,
                            ]),
                        )
                        .await?,
                    "add",
                    Args::new([world.get(&lease, "lease_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_unmark_release_queued`
fn unmark_release_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state_path = locals.take("state_path");
        let lease_id = locals.take("lease_id");
        let key = call(
            world,
            "hermes_cli.active_sessions:_registry_key",
            Args::new([state_path.clone()]),
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.active_sessions:_queued_releases_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let queued = world
                .call(
                    &world
                        .look_up("hermes_cli.active_sessions:_queued_releases")
                        .await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if !queued.is_none() {
                world
                    .call(&queued, "discard", Args::new([lease_id.clone()]))
                    .await?;
                if !world.is_true(&queued).await? {
                    remove_item(
                        world,
                        &world
                            .look_up("hermes_cli.active_sessions:_queued_releases")
                            .await?,
                        &key,
                    )
                    .await?;
                }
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

/// `hermes_cli.active_sessions:_without_queued_releases`
fn without_queued_releases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let entries = locals.take("entries");
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli.active_sessions:_queued_releases")
                    .await?,
            )
            .await?)
        {
            return Ok(entries.clone());
        }
        let mut queued = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.active_sessions:_queued_releases_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            queued = call(
                world,
                "builtins:set",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.active_sessions:_queued_releases")
                            .await?,
                        "get",
                        Args::new([
                            call(
                                world,
                                "hermes_cli.active_sessions:_registry_key",
                                Args::new([path.clone()]),
                            )
                            .await?,
                            Val::tuple([]),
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
        if !world.is_true(&queued).await? {
            return Ok(entries.clone());
        }
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &entries).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let e = thing_5;
                if !(!contains(
                    world,
                    &queued,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 =
                                world.call(&e, "get", Args::new([text("lease_id")])).await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .await?)
                {
                    continue;
                }
                all_3.push(e.clone());
            }
            all_3
        }))
    })
}

/// `hermes_cli.active_sessions:_nonblank_str`
fn nonblank_str(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok({
            let first_1 = Val::Bool(world.is_instance(&v, &world.name("builtins:str")?).await?);
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world.call(&v, "strip", Args::default()).await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.active_sessions:_optional_isinstance`
fn optional_isinstance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        let typ = locals.take("typ");
        Ok({
            let first_1 = Val::Bool(v.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Bool(world.is_instance(&v, &typ).await?)
            }
        })
    })
}

/// `hermes_cli.active_sessions:_registry_pid`
fn registry_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        if world
            .is_instance(&pid, &world.name("builtins:bool")?)
            .await?
            || !(world
                .is_instance(
                    &pid,
                    &Val::tuple([world.name("builtins:int")?, world.name("builtins:str")?]),
                )
                .await?)
        {
            return Ok(Val::Int(0));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:int", Args::new([pid.clone()])).await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_valid_process_start`
fn valid_process_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        if contains(world, &Val::tuple([Val::None, text("")]), &v).await? {
            return Ok(Val::Bool(true));
        }
        let parsed = call(
            world,
            "hermes_cli.active_sessions:_optional_float",
            Args::new([v.clone()]),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(!parsed.is_none());
            if world.is_true(&first_1).await? {
                call(world, "math:isfinite", Args::new([parsed.clone()])).await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.active_sessions:_write_entries`
fn write_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let entries = locals.take("entries");
        let mut base = Val::None;
        let mut done_1 = block(async {
            base = call(
                world,
                "stat:S_IMODE",
                Args::new([world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_mode",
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
                    base = {
                        let first_3 = call(
                            world,
                            "hermes_cli.active_sessions:default_new_file_mode",
                            Args::default(),
                        )
                        .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(384)
                        }
                    };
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
        call(
            world,
            "hermes_cli.active_sessions:atomic_json_write",
            Args::new([path.clone(), {
                let new_4 = NewDict::default();
                new_4.put(text("entries"), entries.clone());
                new_4.done()
            }])
            .with("indent", Val::None)
            .with("sort_keys", Val::Bool(true))
            .with("mode", op(world, Op::And, &base, &Val::Int(504)).await?),
        )
        .await?;
        call(
            world,
            "hermes_cli.active_sessions:_strip_other_access",
            Args::new([world.get(&path, "parent").await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_strip_other_access`
fn strip_other_access(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        if !equal(world, &world.look_up("os:name").await?, &text("posix")).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let mode = call(
                world,
                "stat:S_IMODE",
                Args::new([world
                    .get(
                        &call(world, "os:stat", Args::new([target.clone()])).await?,
                        "st_mode",
                    )
                    .await?]),
            )
            .await?;
            if world
                .is_true(&op(world, Op::And, &mode, &Val::Int(7)).await?)
                .await?
            {
                call(
                    world,
                    "os:chmod",
                    Args::new([
                        target.clone(),
                        op(world, Op::And, &mode, &inverted(&Val::Int(7))?).await?,
                    ]),
                )
                .await?;
            }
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
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_process_start_time`
fn process_start_time(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(
                            &world
                                .call(&psutil, "Process", Args::new([pid.clone()]))
                                .await?,
                            "create_time",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_own_start_time`
fn own_start_time(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = call(world, "os:getpid", Args::default()).await?;
        if (world
            .look_up("hermes_cli.active_sessions:_OWN_START")
            .await?
            .is_none())
            || (!equal(
                world,
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.active_sessions:_OWN_START")
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                &pid,
            )
            .await?)
        {
            let start = call(
                world,
                "hermes_cli.active_sessions:_process_start_time",
                Args::new([pid.clone()]),
            )
            .await?;
            if start.is_none() {
                return Ok(Val::None);
            }
            put_global(
                world,
                "hermes_cli.active_sessions",
                "_OWN_START",
                Val::tuple([pid.clone(), start.clone()]),
            )
            .await?;
        }
        item(
            world,
            &world
                .look_up("hermes_cli.active_sessions:_OWN_START")
                .await?,
            &Val::Int(1),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:_optional_float`
fn optional_float(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() || (equal(world, &value, &text("")).await?) {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(world, "builtins:float", Args::new([value.clone()])).await?,
            ));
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

/// `hermes_cli.active_sessions:_pid_liveness`
fn pid_liveness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let process_start_time = locals.take("process_start_time");
        let lenient = locals.take("lenient");
        let unknown_dead = if world.is_true(&lenient).await? {
            Val::Bool(false)
        } else {
            Val::None
        };
        let mut pid_int = Val::None;
        let mut done_1 = block(async {
            pid_int = call(world, "builtins:int", Args::new([pid.clone()])).await?;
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
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    pid_int = Val::Int(0);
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
        if ordered(world, &pid_int, &Val::Int(0), std::cmp::Ordering::is_le).await? {
            return Ok(unknown_dead.clone());
        }
        let is_self = Val::Bool(
            equal(
                world,
                &pid_int,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?,
        );
        if !world.is_true(&is_self).await? {
            let mut done_3 = block(async {
                let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
                if !(world
                    .is_true(
                        &world
                            .call(&pid_exists, "__call__", Args::new([pid_int.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(Val::Bool(false)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Return(unknown_dead.clone()));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let expected_start = call(
            world,
            "hermes_cli.active_sessions:_optional_float",
            Args::new([process_start_time.clone()]),
        )
        .await?;
        if expected_start.is_none() {
            return Ok(Val::Bool(true));
        }
        let current_start = if world.is_true(&is_self).await? {
            call(
                world,
                "hermes_cli.active_sessions:_own_start_time",
                Args::default(),
            )
            .await?
        } else {
            call(
                world,
                "hermes_cli.active_sessions:_process_start_time",
                Args::new([pid_int.clone()]),
            )
            .await?
        };
        if current_start.is_none() {
            return Ok(if world.is_true(&lenient).await? {
                Val::Bool(true)
            } else {
                Val::None
            });
        }
        Ok(Val::Bool(
            ordered(
                world,
                &call(
                    world,
                    "builtins:abs",
                    Args::new([op(world, Op::Sub, &current_start, &expected_start).await?]),
                )
                .await?,
                &Val::Float(0.001),
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.active_sessions:_prune_dead`
fn prune_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let strict = locals.take("strict");
        let target_session_id = locals.take("target_session_id");
        let target_pid = locals.take("target_pid");
        let targeted = Val::Bool(!target_session_id.is_none() || !target_pid.is_none());
        let live = list(vec![]);
        let mut each_1 = Each::of(world, &entries).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let tracked = {
                let first_3 = strict.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(&entry, "get", Args::new([text("track_liveness")]))
                            .await?]),
                    )
                    .await?
                }
            };
            let mut state = call(
                world,
                "hermes_cli.active_sessions:_pid_liveness",
                Args::new([
                    world.call(&entry, "get", Args::new([text("pid")])).await?,
                    world
                        .call(&entry, "get", Args::new([text("process_start_time")]))
                        .await?,
                ])
                .with("lenient", Val::Bool(!world.is_true(&tracked).await?)),
            )
            .await?;
            if state.is_none() {
                if !world.is_true(&targeted).await?
                    || (!target_session_id.is_none()
                        && (equal(
                            world,
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = world
                                        .call(&entry, "get", Args::new([text("session_id")]))
                                        .await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            &call(
                                world,
                                "builtins:str",
                                Args::new([target_session_id.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                    || (!target_pid.is_none()
                        && (equal(
                            world,
                            &world.call(&entry, "get", Args::new([text("pid")])).await?,
                            &target_pid,
                        )
                        .await?))
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.active_sessions:ActiveSessionRegistryError",
                            Args::new([text("active session owner liveness is unknown")]),
                        )
                        .await?,
                    )
                    .await);
                }
                state = Val::Bool(true);
            }
            if world.is_true(&state).await? {
                world
                    .call(&live, "append", Args::new([entry.clone()]))
                    .await?;
            }
        }
        Ok(live.clone())
    })
}

/// `hermes_cli.active_sessions:ActiveSessionLease.release`
fn active_session_lease_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if world.is_true(&world.get(&this, "released").await?).await?
            || !(world.is_true(&world.get(&this, "enabled").await?).await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.active_sessions:release_active_session",
            Args::new([this.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_clean_metadata`
fn clean_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metadata = locals.take("metadata");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&metadata, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !(world.is_instance(&k, &world.name("builtins:str")?).await?) {
                    continue;
                }
                new_1.put(
                    call(world, "builtins:str", Args::new([k.clone()])).await?,
                    v.clone(),
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.active_sessions:_drop_lease`
fn drop_lease(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state_path = locals.take("state_path");
        let entries = locals.take("entries");
        let lease_id = locals.take("lease_id");
        let kept = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                if !(!equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_4 =
                                world.call(&e, "get", Args::new([text("lease_id")])).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    &lease_id,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(e.clone());
            }
            all_1
        });
        if !equal(
            world,
            &call(world, "builtins:len", Args::new([kept.clone()])).await?,
            &call(world, "builtins:len", Args::new([entries.clone()])).await?,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.active_sessions:_write_entries",
                Args::new([state_path.clone(), kept.clone()]),
            )
            .await?;
        }
        Ok(kept.clone())
    })
}

/// `hermes_cli.active_sessions:_session_holders`
fn session_holders(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let session_id = locals.take("session_id");
        let target = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = session_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &entries).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let e = thing_4;
                if !(world.is_true(&target).await?
                    && (equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = world
                                    .call(&e, "get", Args::new([text("session_id")]))
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        &target,
                    )
                    .await?))
                {
                    continue;
                }
                all_2.push(e.clone());
            }
            all_2
        }))
    })
}

/// `hermes_cli.active_sessions:_holds_session`
fn holds_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let session_id = locals.take("session_id");
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "hermes_cli.active_sessions:_session_holders",
                Args::new([entries.clone(), session_id.clone()]),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.active_sessions:_read_live_entries`
fn read_live_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state_path = locals.take("state_path");
        let track_liveness = locals.take("track_liveness");
        let warn = locals.take("warn");
        let target_session_id = locals.take("target_session_id");
        let target_pid = locals.take("target_pid");
        let mut done_1 = block(async {
            let raw_entries = call(
                world,
                "hermes_cli.active_sessions:_read_entries",
                Args::new([state_path.clone()]).with("strict", Val::Bool(true)),
            )
            .await?;
            return Ok(Flow::Return(Val::tuple([
                raw_entries.clone(),
                call(
                    world,
                    "hermes_cli.active_sessions:_prune_dead",
                    Args::new([raw_entries.clone()])
                        .with("strict", track_liveness.clone())
                        .with("target_session_id", target_session_id.clone())
                        .with("target_pid", target_pid.clone()),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &world
                    .look_up("hermes_cli.active_sessions:ActiveSessionRegistryError")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    if world.is_true(&track_liveness).await? {
                        return Err(error_2.clone());
                    }
                    world
                        .call(
                            &world.look_up("hermes_cli.active_sessions:logger").await?,
                            "warning",
                            Args::new([warn.clone()]),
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

/// `hermes_cli.active_sessions:_lease_entry`
fn lease_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease_id = locals.take("lease_id");
        let session_id = locals.take("session_id");
        let surface = locals.take("surface");
        let metadata = locals.take("metadata");
        let track_liveness = locals.take("track_liveness");
        let now = call(world, "time:time", Args::default()).await?;
        let entry = {
            let new_1 = NewDict::default();
            new_1.put(text("lease_id"), lease_id.clone());
            new_1.put(
                text("session_id"),
                call(world, "builtins:str", Args::new([session_id.clone()])).await?,
            );
            new_1.put(
                text("surface"),
                call(world, "builtins:str", Args::new([surface.clone()])).await?,
            );
            new_1.put(
                text("pid"),
                call(world, "os:getpid", Args::default()).await?,
            );
            new_1.put(
                text("process_start_time"),
                call(
                    world,
                    "hermes_cli.active_sessions:_own_start_time",
                    Args::default(),
                )
                .await?,
            );
            new_1.put(text("started_at"), now.clone());
            new_1.put(text("updated_at"), now.clone());
            new_1.done()
        };
        if world.is_true(&track_liveness).await? {
            put_item(world, &entry, &text("track_liveness"), Val::Bool(true)).await?;
        }
        if world.is_true(&metadata).await? {
            put_item(
                world,
                &entry,
                &text("metadata"),
                call(
                    world,
                    "hermes_cli.active_sessions:_clean_metadata",
                    Args::new([metadata.clone()]),
                )
                .await?,
            )
            .await?;
        }
        Ok(entry.clone())
    })
}

/// `hermes_cli.active_sessions:try_acquire_active_session`
fn try_acquire_active_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let surface = locals.take("surface");
        let config = locals.take("config");
        let metadata = locals.take("metadata");
        let registry_home = locals.take("registry_home");
        let track_liveness = locals.take("track_liveness");
        let max_sessions = call(
            world,
            "hermes_cli.active_sessions:resolve_max_concurrent_sessions",
            Args::new([config.clone()]),
        )
        .await?;
        let lease_id = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let key = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = session_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&key).await? {
            return Ok(Val::tuple([
                call(
                    world,
                    "hermes_cli.active_sessions:ActiveSessionLease",
                    Args::default()
                        .with("lease_id", lease_id.clone())
                        .with("session_id", key.clone())
                        .with(
                            "surface",
                            call(world, "builtins:str", Args::new([surface.clone()])).await?,
                        )
                        .with("enabled", Val::Bool(false)),
                )
                .await?,
                Val::None,
            ]));
        }
        let entry = call(
            world,
            "hermes_cli.active_sessions:_lease_entry",
            Args::default()
                .with("lease_id", lease_id.clone())
                .with("session_id", key.clone())
                .with(
                    "surface",
                    call(world, "builtins:str", Args::new([surface.clone()])).await?,
                )
                .with("metadata", metadata.clone())
                .with("track_liveness", track_liveness.clone()),
        )
        .await?;
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::default().with("registry_home", registry_home.clone()),
            )
            .await?,
        )
        .await?;
        let state_path = Shared::of(part_2);
        let lock_path = part_3;
        let lease = call(
            world,
            "hermes_cli.active_sessions:ActiveSessionLease",
            Args::default()
                .with("lease_id", lease_id.clone())
                .with("session_id", key.clone())
                .with(
                    "surface",
                    call(world, "builtins:str", Args::new([surface.clone()])).await?,
                )
                .with("state_path", state_path.get())
                .with("lock_path", lock_path.clone())
                .with("track_liveness", track_liveness.clone()),
        )
        .await?;
        let scope_4 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([lock_path.clone()]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
let loaded = call(world, "hermes_cli.active_sessions:_read_live_entries", Args::new([state_path.get()]).with("track_liveness", track_liveness.clone()).with("warn", text("Active-session registry is unavailable; refusing the session rather than risking a concurrent writer")).with("target_session_id", key.clone())).await?;
if loaded.is_none() {
return Ok(Flow::Return(Val::tuple([Val::None, call(world, "hermes_cli.active_sessions:ActiveSessionRefusal", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("Hermes could not read the active-session registry at ");
shown_6 += &shown(world, &state_path.get(), ' ', "").await?;
shown_6.push_str(", so it cannot prove this session has no other live owner. Fix or remove that file and try again.");
Val::from(shown_6) }, world.look_up("hermes_cli.active_sessions:SESSION_COORDINATION_UNAVAILABLE").await?])).await?])));
}
let [part_7, part_8] = unpack(world, &loaded).await?;
let raw_entries = part_7;
let entries = Shared::of(part_8);
let pruned = op(world, Op::Sub, &call(world, "builtins:len", Args::new([raw_entries.clone()])).await?, &call(world, "builtins:len", Args::new([entries.get()])).await?).await?;
if world.is_true(&pruned).await? {
world.call(&world.look_up("hermes_cli.active_sessions:logger").await?, "info", Args::new([text("Pruned %d stale active session lease(s)"), pruned.clone()])).await?;
}
let refuse = world.closure("hermes_cli.active_sessions:try_acquire_active_session.<locals>.refuse", &[], try_acquire_active_session_refuse, vec![Param { name: "message", kind: "", default: None }, Param { name: "reason", kind: "", default: None }, Param { name: "log", kind: "", default: None }, Param { name: "args", kind: "*", default: None }], &[("entries", &entries), ("state_path", &state_path)]);
let mut each_9 = Each::of(world, &call(world, "builtins:enumerate", Args::new([entries.get()])).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let [part_11, part_12] = unpack(world, &thing_10).await?;
let index = part_11;
let existing = part_12;
if !equal(world, &call(world, "builtins:str", Args::new([{ let first_13 = world.call(&existing, "get", Args::new([text("session_id")])).await?;
if world.is_true(&first_13).await? { first_13 } else { text("") } }])).await?, &key).await? {
continue;
}
if world.is_true(&call(world, "hermes_cli.active_sessions:_is_same_writer", Args::new([existing.clone(), metadata.clone()])).await?).await? {
let new_14 = entry.clone();
put_item(world, &entries.get(), &index, new_14).await?;
call(world, "hermes_cli.active_sessions:_write_entries", Args::new([state_path.get(), entries.get()])).await?;
return Ok(Flow::Return(Val::tuple([lease.clone(), Val::None])));
}
return Ok(Flow::Return(world.call(&refuse, "__call__", Args::new([call(world, "hermes_cli.active_sessions:session_already_owned_message", Args::new([key.clone(), existing.clone()])).await?, world.look_up("hermes_cli.active_sessions:SESSION_NOT_OWNED").await?, text("Refused active session %s: already held by pid=%s surface=%s"), key.clone(), world.call(&existing, "get", Args::new([text("pid")])).await?, world.call(&existing, "get", Args::new([text("surface")])).await?])).await?));
}
if !max_sessions.is_none() && (ordered(world, &call(world, "builtins:len", Args::new([entries.get()])).await?, &max_sessions, std::cmp::Ordering::is_ge).await?) {
return Ok(Flow::Return(world.call(&refuse, "__call__", Args::new([call(world, "hermes_cli.active_sessions:active_session_limit_message", Args::new([call(world, "builtins:len", Args::new([entries.get()])).await?, max_sessions.clone(), entries.get()])).await?, world.look_up("hermes_cli.active_sessions:MAX_CONCURRENT_SESSIONS").await?, text("Active session limit reached: active=%d max=%d surface=%s"), call(world, "builtins:len", Args::new([entries.get()])).await?, max_sessions.clone(), surface.clone()])).await?));
}
world.call(&entries.get(), "append", Args::new([entry.clone()])).await?;
call(world, "hermes_cli.active_sessions:_write_entries", Args::new([state_path.get(), entries.get()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([lease.clone(), Val::None]))
    })
}

/// `hermes_cli.active_sessions:try_acquire_active_session.<locals>.refuse`
fn try_acquire_active_session_refuse(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let reason = locals.take("reason");
        let log = locals.take("log");
        let args_ = locals.take("args");
        let entries = locals.shared("entries");
        let state_path = locals.shared("state_path");
        call(
            world,
            "hermes_cli.active_sessions:_write_entries",
            Args::new([state_path.get(), entries.get()]),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.active_sessions:logger").await?,
                "info",
                Args::new([log.clone()]).all(&args_, world).await?,
            )
            .await?;
        Ok(Val::tuple([
            Val::None,
            call(
                world,
                "hermes_cli.active_sessions:ActiveSessionRefusal",
                Args::new([message.clone(), reason.clone()]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.active_sessions:release_active_session`
fn release_active_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::new([lease.clone()]),
            )
            .await?,
        )
        .await?;
        let state_path = part_1;
        let lock_path = part_2;
        let scope_3 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([lock_path.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
call(world, "hermes_cli.active_sessions:_unmark_release_queued", Args::new([state_path.clone(), world.get(&lease, "lease_id").await?])).await?;
if world.is_true(&world.get(&lease, "released").await?).await? {
return Ok(Flow::Return(Val::None));
}
let loaded = call(world, "hermes_cli.active_sessions:_read_live_entries", Args::new([state_path.clone()]).with("track_liveness", world.get(&lease, "track_liveness").await?).with("warn", text("Active-session registry is unavailable; preserving it while releasing an untracked lease")).with("target_session_id", world.get(&lease, "session_id").await?)).await?;
if !loaded.is_none() {
call(world, "hermes_cli.active_sessions:_drop_lease", Args::new([state_path.clone(), item(world, &loaded, &Val::Int(1)).await?, world.get(&lease, "lease_id").await?])).await?;
}
world.set(&lease, "released", Val::Bool(true)).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:transfer_active_session`
fn transfer_active_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        let session_id = locals.take("session_id");
        let metadata = locals.take("metadata");
        let new_session_id = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = session_id.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if !world.is_true(&new_session_id).await?
            || world.is_true(&world.get(&lease, "released").await?).await?
        {
            return Ok(Val::Bool(false));
        }
        if !(world.is_true(&world.get(&lease, "enabled").await?).await?) {
            world
                .set(&lease, "session_id", new_session_id.clone())
                .await?;
            return Ok(Val::Bool(true));
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::new([lease.clone()]),
            )
            .await?,
        )
        .await?;
        let state_path = part_2;
        let lock_path = part_3;
        let scope_4 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([lock_path.clone()]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
if world.is_true(&world.get(&lease, "released").await?).await? {
return Ok(Flow::Return(Val::Bool(false)));
}
let loaded = call(world, "hermes_cli.active_sessions:_read_live_entries", Args::new([state_path.clone()]).with("track_liveness", world.get(&lease, "track_liveness").await?).with("warn", text("Active-session registry is unavailable; refusing to overwrite it during lease transfer")).with("target_session_id", world.get(&lease, "session_id").await?)).await?;
if loaded.is_none() {
return Ok(Flow::Return(Val::Bool(false)));
}
let entries = item(world, &loaded, &Val::Int(1)).await?;
let own = { let mut found_6 = None;
let mut each_8 = Each::of(world, &entries).await?;
'search_7: while let Some(thing_9) = each_8.next(world).await? {
let e = thing_9;
if !(equal(world, &call(world, "builtins:str", Args::new([{ let first_10 = world.call(&e, "get", Args::new([text("lease_id")])).await?;
if world.is_true(&first_10).await? { first_10 } else { text("") } }])).await?, &world.get(&lease, "lease_id").await?).await?) { continue; }
found_6 = Some(e.clone());
break 'search_7;
}
match found_6 { Some(found_6) => found_6, None => Val::None } };
if !own.is_none() {
put_item(world, &own, &text("session_id"), new_session_id.clone()).await?;
put_item(world, &own, &text("updated_at"), call(world, "time:time", Args::default()).await?).await?;
if world.is_true(&metadata).await? {
put_item(world, &own, &text("metadata"), call(world, "hermes_cli.active_sessions:_clean_metadata", Args::new([metadata.clone()])).await?).await?;
}
} else if world.is_true(&world.get(&lease, "track_liveness").await?).await? {
world.call(&entries, "append", Args::new([call(world, "hermes_cli.active_sessions:_lease_entry", Args::default().with("lease_id", world.get(&lease, "lease_id").await?).with("session_id", new_session_id.clone()).with("surface", world.get(&lease, "surface").await?).with("metadata", metadata.clone()).with("track_liveness", Val::Bool(true))).await?])).await?;
}
else {
return Ok(Flow::Return(Val::Bool(false)));
}
call(world, "hermes_cli.active_sessions:_write_entries", Args::new([state_path.clone(), entries.clone()])).await?;
world.set(&lease, "session_id", new_session_id.clone()).await?;
return Ok(Flow::Return(Val::Bool(true)));
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:_drop_self_orphans`
fn drop_self_orphans(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let own_live_lease_ids = locals.take("own_live_lease_ids");
        if own_live_lease_ids.is_none() {
            return Ok(entries.clone());
        }
        let pid = call(world, "os:getpid", Args::default()).await?;
        let cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &world
                .look_up("hermes_cli.active_sessions:_SELF_ORPHAN_GRACE_SECONDS")
                .await?,
        )
        .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !((!equal(
                    world,
                    &world.call(&entry, "get", Args::new([text("pid")])).await?,
                    &pid,
                )
                .await?)
                    || (contains(
                        world,
                        &own_live_lease_ids,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(&entry, "get", Args::new([text("lease_id")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?)
                    || (ordered(
                        world,
                        &{
                            let first_5 = call(
                                world,
                                "hermes_cli.active_sessions:_optional_float",
                                Args::new([world
                                    .call(&entry, "get", Args::new([text("started_at")]))
                                    .await?]),
                            )
                            .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                Val::Float(0.0)
                            }
                        },
                        &cutoff,
                        std::cmp::Ordering::is_gt,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(entry.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.active_sessions:_release_orphaned_leases_in_home`
fn release_orphaned_leases_in_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry_home = locals.take("registry_home");
        let live_lease_ids = locals.take("live_lease_ids");
        let state_path = call(
            world,
            "hermes_cli.active_sessions:_state_path",
            Args::new([registry_home.clone()]),
        )
        .await?;
        if !(world
            .is_true(&world.call(&state_path, "exists", Args::default()).await?)
            .await?)
        {
            return Ok(Val::Int(0));
        }
        let scope_1 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([call(
                world,
                "hermes_cli.active_sessions:_lock_path",
                Args::new([registry_home.clone()]),
            )
            .await?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let loaded = call(
                world,
                "hermes_cli.active_sessions:_read_live_entries",
                Args::new([state_path.clone()])
                    .with("track_liveness", Val::Bool(false))
                    .with(
                        "warn",
                        text(
                            "Active-session registry is unavailable; skipping orphaned-lease sweep",
                        ),
                    )
                    .with(
                        "target_pid",
                        call(world, "os:getpid", Args::default()).await?,
                    ),
            )
            .await?;
            if loaded.is_none() {
                return Ok(Flow::Return(Val::Int(0)));
            }
            let entries = item(world, &loaded, &Val::Int(1)).await?;
            let kept = call(
                world,
                "hermes_cli.active_sessions:_drop_self_orphans",
                Args::new([entries.clone(), live_lease_ids.clone()]),
            )
            .await?;
            let dropped = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([entries.clone()])).await?,
                &call(world, "builtins:len", Args::new([kept.clone()])).await?,
            )
            .await?;
            if world.is_true(&dropped).await? {
                call(
                    world,
                    "hermes_cli.active_sessions:_write_entries",
                    Args::new([state_path.clone(), kept.clone()]),
                )
                .await?;
            }
            return Ok(Flow::Return(dropped.clone()));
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

/// `hermes_cli.active_sessions:release_orphaned_leases`
fn release_orphaned_leases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live_lease_ids = locals.take("live_lease_ids");
        let root = call(
            world,
            "hermes_cli.active_sessions:get_default_hermes_root",
            Args::default(),
        )
        .await?;
        let homes = list(vec![root.clone()]);
        let mut done_1 = block(async {
            world
                .call(
                    &homes,
                    "extend",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .call(
                                    &op(world, Op::Div, &root, &text("profiles")).await?,
                                    "iterdir",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            if !(world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli.active_sessions:named_profile_is_live",
                                        Args::new([p.clone()]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                continue;
                            }
                            all_2.push(p.clone());
                        }
                        all_2
                    })]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut dropped = Val::Int(0);
        let mut exc = Val::None;
        let mut each_6 = Each::of(world, &homes).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let home = thing_7;
            let mut done_8 = block(async {
                dropped = change(
                    world,
                    Op::Add,
                    &dropped,
                    &call(
                        world,
                        "hermes_cli.active_sessions:_release_orphaned_leases_in_home",
                        Args::new([home.clone(), live_lease_ids.clone()]),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_9) = &done_8 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_9.clone());
                    done_8 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.active_sessions:logger").await?,
                                "debug",
                                Args::new([
                                    text("orphaned-lease sweep failed for %s: %s"),
                                    home.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_8? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(dropped.clone())
    })
}

/// `hermes_cli.active_sessions:active_session_registry_snapshot`
fn active_session_registry_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let registry_home = locals.take("registry_home");
        let strict = locals.take("strict");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::default().with("registry_home", registry_home.clone()),
            )
            .await?,
        )
        .await?;
        let state_path = part_1;
        let lock_path = part_2;
        let mut raw_entries = Val::None;
        let scope_3 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([lock_path.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            raw_entries = call(
                world,
                "hermes_cli.active_sessions:_read_entries",
                Args::new([state_path.clone()]).with("strict", Val::Bool(true)),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let entries = call(
            world,
            "hermes_cli.active_sessions:_prune_dead",
            Args::new([raw_entries.clone()]).with("strict", strict.clone()),
        )
        .await?;
        if !equal(world, &entries, &raw_entries).await? {
            let live_lease_ids = set(world, {
                let mut all_5 = Vec::new();
                let mut each_6 = Each::of(world, &entries).await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let entry = thing_7;
                    all_5.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_8 = world
                                    .call(&entry, "get", Args::new([text("lease_id")]))
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    );
                }
                all_5
            })
            .await?;
            let dead_lease_ids = set(world, {
                let mut all_9 = Vec::new();
                let mut each_10 = Each::of(world, &raw_entries).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let entry = thing_11;
                    if !(!contains(
                        world,
                        &live_lease_ids,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_12 = world
                                    .call(&entry, "get", Args::new([text("lease_id")]))
                                    .await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_9.push(
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_13 = world
                                    .call(&entry, "get", Args::new([text("lease_id")]))
                                    .await?;
                                if world.is_true(&first_13).await? {
                                    first_13
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    );
                }
                all_9
            })
            .await?;
            let scope_14 = call(
                world,
                "hermes_cli.active_sessions:_FileLock",
                Args::new([lock_path.clone()]),
            )
            .await?;
            enter(world, &scope_14).await?;
            let done_15 = block(async {
                let current_entries = call(
                    world,
                    "hermes_cli.active_sessions:_read_entries",
                    Args::new([state_path.clone()]).with("strict", Val::Bool(true)),
                )
                .await?;
                let kept_entries = list({
                    let mut all_16 = Vec::new();
                    let mut each_17 = Each::of(world, &current_entries).await?;
                    while let Some(thing_18) = each_17.next(world).await? {
                        let entry = thing_18;
                        if !(!contains(
                            world,
                            &dead_lease_ids,
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_19 = world
                                        .call(&entry, "get", Args::new([text("lease_id")]))
                                        .await?;
                                    if world.is_true(&first_19).await? {
                                        first_19
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_16.push(entry.clone());
                    }
                    all_16
                });
                if !equal(
                    world,
                    &call(world, "builtins:len", Args::new([kept_entries.clone()])).await?,
                    &call(world, "builtins:len", Args::new([current_entries.clone()])).await?,
                )
                .await?
                {
                    call(
                        world,
                        "hermes_cli.active_sessions:_write_entries",
                        Args::new([state_path.clone(), kept_entries.clone()]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_14, done_15).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.active_sessions:active_session_holders_guard`
fn active_session_holders_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let registry_home = locals.take("registry_home");
        let own_live_lease_ids = locals.take("own_live_lease_ids");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::default().with("registry_home", registry_home.clone()),
            )
            .await?,
        )
        .await?;
        let state_path = part_1;
        let lock_path = part_2;
        let scope_3 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([lock_path.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let mut entries = call(
                world,
                "hermes_cli.active_sessions:_prune_dead",
                Args::new([call(
                    world,
                    "hermes_cli.active_sessions:_read_entries",
                    Args::new([state_path.clone()]).with("strict", Val::Bool(true)),
                )
                .await?])
                .with("strict", Val::Bool(true))
                .with("target_session_id", session_id.clone()),
            )
            .await?;
            entries = call(
                world,
                "hermes_cli.active_sessions:_drop_self_orphans",
                Args::new([entries.clone(), own_live_lease_ids.clone()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.active_sessions:_write_entries",
                Args::new([state_path.clone(), entries.clone()]),
            )
            .await?;
            locals
                .give(list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.active_sessions:_session_holders",
                            Args::new([entries.clone(), session_id.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let e = thing_7;
                        all_5.push(call(world, "builtins:dict", Args::new([e.clone()])).await?);
                    }
                    all_5
                }))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.active_sessions:active_session_liveness_guard`
fn active_session_liveness_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let registry_home = locals.take("registry_home");
        let own_live_lease_ids = locals.take("own_live_lease_ids");
        let scope_1 = call(
            world,
            "hermes_cli.active_sessions:active_session_holders_guard",
            Args::new([session_id.clone()])
                .with("registry_home", registry_home.clone())
                .with("own_live_lease_ids", own_live_lease_ids.clone()),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let holders = entered_3;
            locals
                .give(call(world, "builtins:bool", Args::new([holders.clone()])).await?)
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

/// `hermes_cli.active_sessions:release_active_session_liveness_guard`
fn release_active_session_liveness_guard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        let session_id = locals.take("session_id");
        let own_live_lease_ids = locals.take("own_live_lease_ids");
        if !(world.is_true(&world.get(&lease, "enabled").await?).await?)
            || world.is_true(&world.get(&lease, "released").await?).await?
        {
            let home = if !world.get(&lease, "state_path").await?.is_none() {
                world.get(&lease, "state_path.parent.parent").await?
            } else {
                Val::None
            };
            let scope_1 = call(
                world,
                "hermes_cli.active_sessions:active_session_liveness_guard",
                Args::new([session_id.clone()])
                    .with("registry_home", home.clone())
                    .with("own_live_lease_ids", own_live_lease_ids.clone()),
            )
            .await?;
            let entered_3 = enter(world, &scope_1).await?;
            let done_2 = block(async {
                let active = entered_3;
                locals.give(active.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::None);
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.active_sessions:_lease_paths",
                Args::new([lease.clone()]),
            )
            .await?,
        )
        .await?;
        let state_path = part_4;
        let lock_path = part_5;
        let scope_6 = call(
            world,
            "hermes_cli.active_sessions:_FileLock",
            Args::new([lock_path.clone()]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            call(
                world,
                "hermes_cli.active_sessions:_unmark_release_queued",
                Args::new([state_path.clone(), world.get(&lease, "lease_id").await?]),
            )
            .await?;
            let entries = call(
                world,
                "hermes_cli.active_sessions:_prune_dead",
                Args::new([call(
                    world,
                    "hermes_cli.active_sessions:_read_entries",
                    Args::new([state_path.clone()]).with("strict", Val::Bool(true)),
                )
                .await?])
                .with("strict", Val::Bool(true))
                .with("target_session_id", session_id.clone()),
            )
            .await?;
            let mut kept = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &entries).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let e = thing_10;
                    if !(!equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_11 =
                                    world.call(&e, "get", Args::new([text("lease_id")])).await?;
                                if world.is_true(&first_11).await? {
                                    first_11
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        &world.get(&lease, "lease_id").await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_8.push(e.clone());
                }
                all_8
            });
            kept = call(
                world,
                "hermes_cli.active_sessions:_drop_self_orphans",
                Args::new([kept.clone(), own_live_lease_ids.clone()]),
            )
            .await?;
            if !equal(
                world,
                &call(world, "builtins:len", Args::new([kept.clone()])).await?,
                &call(world, "builtins:len", Args::new([entries.clone()])).await?,
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.active_sessions:_write_entries",
                    Args::new([state_path.clone(), kept.clone()]),
                )
                .await?;
            }
            world.set(&lease, "released", Val::Bool(true)).await?;
            locals
                .give(
                    call(
                        world,
                        "hermes_cli.active_sessions:_holds_session",
                        Args::new([kept.clone(), session_id.clone()]),
                    )
                    .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.active_sessions:coerce_max_concurrent_sessions",
        coerce_max_concurrent_sessions
    ),
    code!(
        "hermes_cli.active_sessions:resolve_max_concurrent_sessions",
        resolve_max_concurrent_sessions
    ),
    code!("hermes_cli.active_sessions:format_age", format_age),
    code!(
        "hermes_cli.active_sessions:summarize_holders",
        summarize_holders
    ),
    code!(
        "hermes_cli.active_sessions:active_session_limit_message",
        active_session_limit_message
    ),
    code!(
        "hermes_cli.active_sessions:ActiveSessionRefusal.__new__",
        active_session_refusal_new
    ),
    code!(
        "hermes_cli.active_sessions:ActiveSessionRefusal.__getnewargs_ex__",
        active_session_refusal_getnewargs_ex
    ),
    code!(
        "hermes_cli.active_sessions:format_refusal_stderr",
        format_refusal_stderr
    ),
    code!("hermes_cli.active_sessions:_is_same_writer", is_same_writer),
    code!(
        "hermes_cli.active_sessions:session_owner_details",
        session_owner_details
    ),
    code!(
        "hermes_cli.active_sessions:is_authority_lease",
        is_authority_lease
    ),
    code!(
        "hermes_cli.active_sessions:lease_holder_facts",
        lease_holder_facts
    ),
    code!(
        "hermes_cli.active_sessions:session_already_owned_message",
        session_already_owned_message
    ),
    code!("hermes_cli.active_sessions:_registry_home", registry_home),
    code!("hermes_cli.active_sessions:_state_path", state_path),
    code!("hermes_cli.active_sessions:_lock_path", lock_path),
    code!("hermes_cli.active_sessions:_lease_paths", lease_paths),
    code!("hermes_cli.active_sessions:_flock", flock),
    code!(
        "hermes_cli.active_sessions:_FileLock.__init__",
        file_lock_init
    ),
    code!(
        "hermes_cli.active_sessions:_FileLock.__enter__",
        file_lock_enter
    ),
    code!(
        "hermes_cli.active_sessions:_FileLock.__exit__",
        file_lock_exit
    ),
    code!("hermes_cli.active_sessions:_read_entries", read_entries),
    code!("hermes_cli.active_sessions:_registry_key", registry_key),
    code!(
        "hermes_cli.active_sessions:mark_release_queued",
        mark_release_queued
    ),
    code!(
        "hermes_cli.active_sessions:_unmark_release_queued",
        unmark_release_queued
    ),
    code!(
        "hermes_cli.active_sessions:_without_queued_releases",
        without_queued_releases
    ),
    code!("hermes_cli.active_sessions:_nonblank_str", nonblank_str),
    code!(
        "hermes_cli.active_sessions:_optional_isinstance",
        optional_isinstance
    ),
    code!("hermes_cli.active_sessions:_registry_pid", registry_pid),
    code!(
        "hermes_cli.active_sessions:_valid_process_start",
        valid_process_start
    ),
    code!("hermes_cli.active_sessions:_write_entries", write_entries),
    code!(
        "hermes_cli.active_sessions:_strip_other_access",
        strip_other_access
    ),
    code!(
        "hermes_cli.active_sessions:_process_start_time",
        process_start_time
    ),
    code!("hermes_cli.active_sessions:_own_start_time", own_start_time),
    code!("hermes_cli.active_sessions:_optional_float", optional_float),
    code!("hermes_cli.active_sessions:_pid_liveness", pid_liveness),
    code!("hermes_cli.active_sessions:_prune_dead", prune_dead),
    code!(
        "hermes_cli.active_sessions:ActiveSessionLease.release",
        active_session_lease_release
    ),
    code!("hermes_cli.active_sessions:_clean_metadata", clean_metadata),
    code!("hermes_cli.active_sessions:_drop_lease", drop_lease),
    code!(
        "hermes_cli.active_sessions:_session_holders",
        session_holders
    ),
    code!("hermes_cli.active_sessions:_holds_session", holds_session),
    code!(
        "hermes_cli.active_sessions:_read_live_entries",
        read_live_entries
    ),
    code!("hermes_cli.active_sessions:_lease_entry", lease_entry),
    code!(
        "hermes_cli.active_sessions:try_acquire_active_session",
        try_acquire_active_session
    ),
    code!(
        "hermes_cli.active_sessions:release_active_session",
        release_active_session
    ),
    code!(
        "hermes_cli.active_sessions:transfer_active_session",
        transfer_active_session
    ),
    code!(
        "hermes_cli.active_sessions:_drop_self_orphans",
        drop_self_orphans
    ),
    code!(
        "hermes_cli.active_sessions:_release_orphaned_leases_in_home",
        release_orphaned_leases_in_home
    ),
    code!(
        "hermes_cli.active_sessions:release_orphaned_leases",
        release_orphaned_leases
    ),
    code!(
        "hermes_cli.active_sessions:active_session_registry_snapshot",
        active_session_registry_snapshot
    ),
    code!(
        "hermes_cli.active_sessions:active_session_holders_guard",
        active_session_holders_guard
    ),
    code!(
        "hermes_cli.active_sessions:active_session_liveness_guard",
        active_session_liveness_guard
    ),
    code!(
        "hermes_cli.active_sessions:release_active_session_liveness_guard",
        release_active_session_liveness_guard
    ),
];
