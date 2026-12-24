//! `cron.suggestions` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.suggestions:_current_suggestions_file`
fn current_suggestions_file(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = world.look_up("cron.suggestions:SUGGESTIONS_FILE").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(
                                &call(world, "cron.suggestions:get_hermes_home", Args::default())
                                    .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &text("cron"),
                    )
                    .await?,
                    &text("suggestions.json"),
                )
                .await?
            }
        })
    })
}

/// `cron.suggestions:_ensure_dir`
fn ensure_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ensure_cron_dir = world.look_up("cron.jobs:_ensure_cron_dir").await?;
        world
            .call(
                &ensure_cron_dir,
                "__call__",
                Args::new([world
                    .get(
                        &call(
                            world,
                            "cron.suggestions:_current_suggestions_file",
                            Args::default(),
                        )
                        .await?,
                        "parent",
                    )
                    .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.suggestions:_load_raw`
fn load_raw(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestions_file = call(
            world,
            "cron.suggestions:_current_suggestions_file",
            Args::default(),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&suggestions_file, "exists", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("suggestions"), list(vec![]));
                new_1.done()
            });
        }
        let mut data = Val::None;
        let mut done_2 = block(async {
            let scope_3 = call(
                world,
                "builtins:open",
                Args::new([suggestions_file.clone(), text("r")])
                    .with("encoding", text("utf-8-sig")),
            )
            .await?;
            let entered_5 = enter(world, &scope_3).await?;
            let done_4 = block(async {
                let f = entered_5;
                data = call(world, "json:load", Args::new([f.clone()])).await?;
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
        .await;
        if let Err(error_6) = &done_2 {
            let error_6 = error_6.clone();
            if takes(
                world,
                &error_6,
                &Val::tuple([
                    world.look_up("json:JSONDecodeError").await?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let e = Val::from(error_6.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.suggestions:logger").await?,
                            "warning",
                            Args::new([
                                text("suggestions.json unreadable (%s); starting empty"),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return({
                        let new_7 = NewDict::default();
                        new_7.put(text("suggestions"), list(vec![]));
                        new_7.done()
                    }));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(
                    &world
                        .call(&data, "get", Args::new([text("suggestions")]))
                        .await?,
                    &world.name("builtins:list")?,
                )
                .await?
        {
            return Ok(data.clone());
        }
        if world
            .is_instance(&data, &world.name("builtins:list")?)
            .await?
        {
            return Ok({
                let new_8 = NewDict::default();
                new_8.put(text("suggestions"), data.clone());
                new_8.done()
            });
        }
        world
            .call(
                &world.look_up("cron.suggestions:logger").await?,
                "warning",
                Args::new([text("suggestions.json malformed; starting empty")]),
            )
            .await?;
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("suggestions"), list(vec![]));
            new_9.done()
        })
    })
}

/// `cron.suggestions:_save_raw`
fn save_raw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestions = locals.take("suggestions");
        call(world, "cron.suggestions:_ensure_dir", Args::default()).await?;
        let payload = {
            let new_1 = NewDict::default();
            new_1.put(text("suggestions"), suggestions.clone());
            new_1.put(
                text("updated_at"),
                world
                    .call(
                        &call(world, "cron.suggestions:_hermes_now", Args::default()).await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        };
        call(
            world,
            "cron.suggestions:atomic_json_write",
            Args::new([
                call(
                    world,
                    "cron.suggestions:_current_suggestions_file",
                    Args::default(),
                )
                .await?,
                payload.clone(),
            ])
            .with("mode", Val::Int(384)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.suggestions:load_suggestions`
fn load_suggestions(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(world, "cron.suggestions:_load_raw", Args::default()).await?,
                "get",
                Args::new([text("suggestions"), list(vec![])]),
            )
            .await
    })
}

/// `cron.suggestions:_pending`
fn pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestions = locals.take("suggestions");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &suggestions).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                if !(equal(
                    world,
                    &world.call(&s, "get", Args::new([text("status")])).await?,
                    &world.look_up("cron.suggestions:_STATUS_PENDING").await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(s.clone());
            }
            all_1
        }))
    })
}

/// `cron.suggestions:list_pending`
fn list_pending(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "cron.suggestions:_pending",
            Args::new([call(world, "cron.suggestions:load_suggestions", Args::default()).await?]),
        )
        .await
    })
}

/// `cron.suggestions:add_suggestion`
fn add_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        let description = locals.take("description");
        let source = locals.take("source");
        let job_spec = locals.take("job_spec");
        let dedup_key = locals.take("dedup_key");
        if !contains(
            world,
            &world.look_up("cron.suggestions:VALID_SOURCES").await?,
            &source,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("unknown suggestion source: ");
                        shown_1 += &shown(world, &source, 'r', "").await?;
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(&world.call(&title, "strip", Args::default()).await?)
            .await?)
            || !(world
                .is_true(&world.call(&dedup_key, "strip", Args::default()).await?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("title and dedup_key are required")]),
                )
                .await?,
            )
            .await);
        }
        let scope_2 = world.look_up("cron.suggestions:_suggestions_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let suggestions = world
                .call(
                    &call(world, "cron.suggestions:_load_raw", Args::default()).await?,
                    "get",
                    Args::new([text("suggestions"), list(vec![])]),
                )
                .await?;
            if {
                let mut found_4 = false;
                let mut each_6 = Each::of(world, &suggestions).await?;
                'search_5: while let Some(thing_7) = each_6.next(world).await? {
                    let existing = thing_7;
                    if (equal(
                        world,
                        &world
                            .call(&existing, "get", Args::new([text("dedup_key")]))
                            .await?,
                        &dedup_key,
                    )
                    .await?)
                        && (contains(
                            world,
                            &Val::tuple([
                                world.look_up("cron.suggestions:_STATUS_DISMISSED").await?,
                                world.look_up("cron.suggestions:_STATUS_ACCEPTED").await?,
                                world.look_up("cron.suggestions:_STATUS_PENDING").await?,
                            ]),
                            &world
                                .call(&existing, "get", Args::new([text("status")]))
                                .await?,
                        )
                        .await?)
                    {
                        found_4 = true;
                        break 'search_5;
                    }
                }
                found_4
            } {
                return Ok(Flow::Return(Val::None));
            }
            if ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([call(
                        world,
                        "cron.suggestions:_pending",
                        Args::new([suggestions.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &world.look_up("cron.suggestions:MAX_PENDING").await?,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                world
                    .call(
                        &world.look_up("cron.suggestions:logger").await?,
                        "info",
                        Args::new([
                            text("Suggestion backlog full (%d); dropping %r"),
                            world.look_up("cron.suggestions:MAX_PENDING").await?,
                            title.clone(),
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let record = {
                let new_8 = NewDict::default();
                new_8.put(
                    text("id"),
                    item(
                        world,
                        &world
                            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                            .await?,
                        &slice(world, Val::None, Val::Int(12), Val::None).await?,
                    )
                    .await?,
                );
                new_8.put(
                    text("title"),
                    world.call(&title, "strip", Args::default()).await?,
                );
                new_8.put(
                    text("description"),
                    world.call(&description, "strip", Args::default()).await?,
                );
                new_8.put(text("source"), source.clone());
                new_8.put(text("job_spec"), job_spec.clone());
                new_8.put(
                    text("dedup_key"),
                    world.call(&dedup_key, "strip", Args::default()).await?,
                );
                new_8.put(
                    text("status"),
                    world.look_up("cron.suggestions:_STATUS_PENDING").await?,
                );
                new_8.put(
                    text("created_at"),
                    world
                        .call(
                            &call(world, "cron.suggestions:_hermes_now", Args::default()).await?,
                            "isoformat",
                            Args::default(),
                        )
                        .await?,
                );
                new_8.done()
            };
            world
                .call(&suggestions, "append", Args::new([record.clone()]))
                .await?;
            call(
                world,
                "cron.suggestions:_save_raw",
                Args::new([suggestions.clone()]),
            )
            .await?;
            return Ok(Flow::Return(record.clone()));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.suggestions:get_suggestion`
fn get_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ref_ = locals.take("ref");
        let suggestions = call(world, "cron.suggestions:load_suggestions", Args::default()).await?;
        let mut s = Val::None;
        let mut each_1 = Each::of(world, &suggestions).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            s = thing_2;
            if equal(
                world,
                &world.call(&s, "get", Args::new([text("id")])).await?,
                &ref_,
            )
            .await?
            {
                return Ok(s.clone());
            }
        }
        if world
            .is_true(&world.call(&ref_, "isdigit", Args::default()).await?)
            .await?
        {
            let pending = call(
                world,
                "cron.suggestions:_pending",
                Args::new([suggestions.clone()]),
            )
            .await?;
            let idx = op(
                world,
                Op::Sub,
                &call(world, "builtins:int", Args::new([ref_.clone()])).await?,
                &Val::Int(1),
            )
            .await?;
            if 'compare: {
                let side_5 = Val::Int(0);
                let side_3 = idx.clone();
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_4 = call(world, "builtins:len", Args::new([pending.clone()])).await?;
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                true
            } {
                return item(world, &pending, &idx).await;
            }
        }
        let mut each_6 = Each::of(world, &suggestions).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            s = thing_7;
            if equal(
                world,
                &world
                    .call(
                        &world
                            .call(&s, "get", Args::new([text("title"), text("")]))
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &world.call(&ref_, "lower", Args::default()).await?,
            )
            .await?
            {
                return Ok(s.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `cron.suggestions:_set_status`
fn set_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suggestion_id = locals.take("suggestion_id");
        let status = locals.take("status");
        let scope_1 = world.look_up("cron.suggestions:_suggestions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let suggestions = world
                .call(
                    &call(world, "cron.suggestions:_load_raw", Args::default()).await?,
                    "get",
                    Args::new([text("suggestions"), list(vec![])]),
                )
                .await?;
            let mut each_3 = Each::of(world, &suggestions).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let s = thing_4;
                if equal(
                    world,
                    &world.call(&s, "get", Args::new([text("id")])).await?,
                    &suggestion_id,
                )
                .await?
                {
                    put_item(world, &s, &text("status"), status.clone()).await?;
                    put_item(
                        world,
                        &s,
                        &text("resolved_at"),
                        world
                            .call(
                                &call(world, "cron.suggestions:_hermes_now", Args::default())
                                    .await?,
                                "isoformat",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    call(
                        world,
                        "cron.suggestions:_save_raw",
                        Args::new([suggestions.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::Bool(true)));
                }
            }
            return Ok(Flow::Return(Val::Bool(false)));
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

/// `cron.suggestions:dismiss_suggestion`
fn dismiss_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ref_ = locals.take("ref");
        let s = call(
            world,
            "cron.suggestions:get_suggestion",
            Args::new([ref_.clone()]),
        )
        .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([s.clone()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "cron.suggestions:_set_status",
                    Args::new([
                        item(world, &s, &text("id")).await?,
                        world.look_up("cron.suggestions:_STATUS_DISMISSED").await?,
                    ]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `cron.suggestions:accept_suggestion`
fn accept_suggestion(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ref_ = locals.take("ref");
        let origin = locals.take("origin");
        let s = call(
            world,
            "cron.suggestions:get_suggestion",
            Args::new([ref_.clone()]),
        )
        .await?;
        if !world.is_true(&s).await?
            || (!equal(
                world,
                &world.call(&s, "get", Args::new([text("status")])).await?,
                &world.look_up("cron.suggestions:_STATUS_PENDING").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let cronschedulerregistrationerror = world
            .look_up("cron.scheduler:CronSchedulerRegistrationError")
            .await?;
        let create_job_with_scheduler_registration = world
            .look_up("cron.scheduler:create_job_with_scheduler_registration")
            .await?;
        let spec = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_1 = world.call(&s, "get", Args::new([text("job_spec")])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        if !origin.is_none() && (!contains(world, &spec, &text("origin")).await?) {
            put_item(world, &spec, &text("origin"), origin.clone()).await?;
        }
        let mut job = Val::None;
        let mut done_2 = block(async {
            job = world
                .call(
                    &create_job_with_scheduler_registration,
                    "__call__",
                    Args::default().all_named(&spec, world).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &cronschedulerregistrationerror).await? {
                done_2 = block(async {
                    call(
                        world,
                        "cron.suggestions:_set_status",
                        Args::new([
                            item(world, &s, &text("id")).await?,
                            world.look_up("cron.suggestions:_STATUS_ACCEPTED").await?,
                        ]),
                    )
                    .await?;
                    return Err(error_3.clone());
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.suggestions:_set_status",
            Args::new([
                item(world, &s, &text("id")).await?,
                world.look_up("cron.suggestions:_STATUS_ACCEPTED").await?,
            ]),
        )
        .await?;
        Ok(job.clone())
    })
}

/// `cron.suggestions:clear_resolved`
fn clear_resolved(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("cron.suggestions:_suggestions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let suggestions = world
                .call(
                    &call(world, "cron.suggestions:_load_raw", Args::default()).await?,
                    "get",
                    Args::new([text("suggestions"), list(vec![])]),
                )
                .await?;
            let kept = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &suggestions).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let s = thing_5;
                    if !(!equal(
                        world,
                        &world.call(&s, "get", Args::new([text("status")])).await?,
                        &world.look_up("cron.suggestions:_STATUS_ACCEPTED").await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_3.push(s.clone());
                }
                all_3
            });
            let removed = op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([suggestions.clone()])).await?,
                &call(world, "builtins:len", Args::new([kept.clone()])).await?,
            )
            .await?;
            if world.is_true(&removed).await? {
                call(
                    world,
                    "cron.suggestions:_save_raw",
                    Args::new([kept.clone()]),
                )
                .await?;
            }
            return Ok(Flow::Return(removed.clone()));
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

pub(super) static NAMES: Names = &[
    code!(
        "cron.suggestions:_current_suggestions_file",
        current_suggestions_file
    ),
    code!("cron.suggestions:_ensure_dir", ensure_dir),
    code!("cron.suggestions:_load_raw", load_raw),
    code!("cron.suggestions:_save_raw", save_raw),
    code!("cron.suggestions:load_suggestions", load_suggestions),
    code!("cron.suggestions:_pending", pending),
    code!("cron.suggestions:list_pending", list_pending),
    code!("cron.suggestions:add_suggestion", add_suggestion),
    code!("cron.suggestions:get_suggestion", get_suggestion),
    code!("cron.suggestions:_set_status", set_status),
    code!("cron.suggestions:dismiss_suggestion", dismiss_suggestion),
    code!("cron.suggestions:accept_suggestion", accept_suggestion),
    code!("cron.suggestions:clear_resolved", clear_resolved),
];
