//! `gateway.session_pending_controls` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_pending_controls:_stamps`
fn stamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let created_at = locals.take("created_at");
        let deadline_at = locals.take("deadline_at");
        Ok(if deadline_at.is_none() {
            NewDict::default().done()
        } else {
            {
                let new_1 = NewDict::default();
                new_1.put(text("created_at"), created_at.clone());
                new_1.put(text("deadline_at"), deadline_at.clone());
                new_1.done()
            }
        })
    })
}

/// `gateway.session_pending_controls:PendingControls.settle_restored`
fn pending_controls_settle_restored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let prompt_id = locals.take("prompt_id");
        let scope_1 = world.get(&this, "events.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !prompt_id.is_none()
                && (!equal(
                    world,
                    &world
                        .call(
                            &world.get(&this, "restored").await?,
                            "get",
                            Args::new([prompt_id.clone()]),
                        )
                        .await?,
                    &generation,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let settled = if !prompt_id.is_none() {
                list(vec![prompt_id.clone()])
            } else {
                list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&this, "restored").await?,
                                "items",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let [part_6, part_7] = unpack(world, &thing_5).await?;
                        let key_2 = part_6;
                        let owner = part_7;
                        if !(equal(world, &owner, &generation).await?) {
                            continue;
                        }
                        all_3.push(key_2.clone());
                    }
                    all_3
                })
            };
            let mut each_8 = Each::of(world, &settled).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let key = thing_9;
                world
                    .call(
                        &world.get(&this, "restored").await?,
                        "pop",
                        Args::new([key.clone(), Val::None]),
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "events").await?,
                        "publish",
                        Args::new([session_id.clone(), {
                            let new_10 = NewDict::default();
                            new_10.put(text("prompt_id"), key.clone());
                            new_10.put(text("execution_generation"), generation.clone());
                            new_10.done()
                        }])
                        .with("event_type", text("clarify.settled")),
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

/// `gateway.session_pending_controls:PendingControls.register`
fn pending_controls_register(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let route = locals.take("route");
        let generation = locals.take("generation");
        let data = locals.take("data");
        let timeout_s = locals.take("timeout_s");
        let created_at = locals.take("created_at");
        let deadline_at = locals.take("deadline_at");
        let redact_approval_command = world
            .look_up("gateway.run:_redact_approval_command")
            .await?;
        let scope_1 = world.get(&this, "events.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let prompt_id = item(world, &data, &text("request_id")).await?;
            let choices = list(vec![text("once"), text("deny")]);
            if world
                .is_true(
                    &world
                        .call(
                            &data,
                            "get",
                            Args::new([text("allow_session"), Val::Bool(true)]),
                        )
                        .await?,
                )
                .await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &data,
                                "get",
                                Args::new([text("smart_denied"), Val::Bool(false)]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(&choices, "append", Args::new([text("session")]))
                    .await?;
            }
            if world
                .is_true(
                    &world
                        .call(
                            &data,
                            "get",
                            Args::new([text("allow_permanent"), Val::Bool(true)]),
                        )
                        .await?,
                )
                .await?
                && !(world
                    .is_true(
                        &world
                            .call(
                                &data,
                                "get",
                                Args::new([text("smart_denied"), Val::Bool(false)]),
                            )
                            .await?,
                    )
                    .await?)
            {
                world
                    .call(&choices, "append", Args::new([text("always")]))
                    .await?;
            }
            let prompt = {
                let new_3 = NewDict::default();
                new_3.put(text("kind"), text("approval"));
                new_3.put(text("prompt_id"), prompt_id.clone());
                new_3.put(text("execution_generation"), generation.clone());
                new_3.put(
                    text("command"),
                    world
                        .call(
                            &redact_approval_command,
                            "__call__",
                            Args::new([world
                                .call(&data, "get", Args::new([text("command"), text("")]))
                                .await?]),
                        )
                        .await?,
                );
                new_3.put(
                    text("description"),
                    world
                        .call(
                            &redact_approval_command,
                            "__call__",
                            Args::new([world
                                .call(&data, "get", Args::new([text("description"), text("")]))
                                .await?]),
                        )
                        .await?,
                );
                new_3.put(text("choices"), choices.clone());
                new_3.done()
            };
            if contains(world, &data, &text("edit")).await? {
                put_item(
                    world,
                    &prompt,
                    &text("edit"),
                    call(
                        world,
                        "gateway.session_pending_controls:deepcopy",
                        Args::new([item(world, &data, &text("edit")).await?]),
                    )
                    .await?,
                )
                .await?;
                put_item(
                    world,
                    &prompt,
                    &text("choices"),
                    list(vec![text("once"), text("deny")]),
                )
                .await?;
            }
            if !timeout_s.is_none() {
                put_item(world, &prompt, &text("timeout_s"), timeout_s.clone()).await?;
            }
            world
                .call(
                    &prompt,
                    "update",
                    Args::new([call(
                        world,
                        "gateway.session_pending_controls:_stamps",
                        Args::new([created_at.clone(), deadline_at.clone()]),
                    )
                    .await?]),
                )
                .await?;
            let new_4 = Val::tuple([route.clone(), prompt.clone()]);
            put_item(
                world,
                &world.get(&this, "pending").await?,
                &prompt_id,
                new_4,
            )
            .await?;
            world
                .call(
                    &world.get(&this, "events").await?,
                    "publish",
                    Args::new([session_id.clone(), prompt.clone()])
                        .with("event_type", text("approval.request")),
                )
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_pending_controls:deepcopy",
                    Args::new([prompt.clone()]),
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

/// `gateway.session_pending_controls:PendingControls.register_clarify`
fn pending_controls_register_clarify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let entry = locals.take("entry");
        let timeout_s = locals.take("timeout_s");
        let created_at = locals.take("created_at");
        let deadline_at = locals.take("deadline_at");
        let redact_approval_command = world
            .look_up("gateway.run:_redact_approval_command")
            .await?;
        let scope_1 = world.get(&this, "events.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let prompt = {
                let new_3 = NewDict::default();
                new_3.put(text("kind"), text("clarify"));
                new_3.put(text("prompt_id"), world.get(&entry, "clarify_id").await?);
                new_3.put(text("execution_generation"), generation.clone());
                new_3.put(
                    text("question"),
                    world
                        .call(
                            &redact_approval_command,
                            "__call__",
                            Args::new([world.get(&entry, "question").await?]),
                        )
                        .await?,
                );
                new_3.put(
                    text("choices"),
                    list({
                        let mut all_4 = Vec::new();
                        let mut each_5 = Each::of(world, &{
                            let first_7 = world.get(&entry, "choices").await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                list(vec![])
                            }
                        })
                        .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let c = thing_6;
                            all_4.push(
                                world
                                    .call(
                                        &redact_approval_command,
                                        "__call__",
                                        Args::new([c.clone()]),
                                    )
                                    .await?,
                            );
                        }
                        all_4
                    }),
                );
                new_3.put(
                    text("multi_select"),
                    world.get(&entry, "multi_select").await?,
                );
                new_3.done()
            };
            if !timeout_s.is_none() {
                put_item(world, &prompt, &text("timeout_s"), timeout_s.clone()).await?;
            }
            world
                .call(
                    &prompt,
                    "update",
                    Args::new([call(
                        world,
                        "gateway.session_pending_controls:_stamps",
                        Args::new([created_at.clone(), deadline_at.clone()]),
                    )
                    .await?]),
                )
                .await?;
            let new_8 = Val::tuple([entry.clone(), prompt.clone()]);
            put_item(
                world,
                &world.get(&this, "pending").await?,
                &world.get(&entry, "clarify_id").await?,
                new_8,
            )
            .await?;
            world
                .call(
                    &world.get(&this, "events").await?,
                    "publish",
                    Args::new([session_id.clone(), prompt.clone()])
                        .with("event_type", text("clarify.request")),
                )
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_pending_controls:deepcopy",
                    Args::new([prompt.clone()]),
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

/// `gateway.session_pending_controls:PendingControls.waiting_kinds`
fn pending_controls_waiting_kinds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "events.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
return Ok(Flow::Return(call(world, "builtins:sorted", Args::new([set(world, { let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.call(&world.get(&this, "pending").await?, "items", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7] = unpack(world, &thing_5).await?;
let prompt_id = part_6;
let [part_8, part_9] = unpack(world, &part_7).await?;
let route = part_8;
let prompt = part_9;
if !((contains(world, &world.get(&this, "remote_responders").await?, &prompt_id).await?) || world.is_true(&if equal(world, &item(world, &prompt, &text("kind")).await?, &text("clarify")).await? { Val::Bool(!(world.is_true(&world.call(&world.get(&route, "event").await?, "is_set", Args::default()).await?).await?)) } else { Val::Bool({ let mut found_10 = false;
let mut each_12 = Each::of(world, &call(world, "gateway.session_pending_controls:list_gateway_approvals", Args::new([route.clone()])).await?).await?;
'search_11: while let Some(thing_13) = each_12.next(world).await? {
let p = thing_13;
if (equal(world, &item(world, &p, &text("request_id")).await?, &prompt_id).await?) {
found_10 = true;
break 'search_11;
}
}
found_10 }) }).await?) { continue; }
all_3.push(item(world, &prompt, &text("kind")).await?);
}
all_3 }).await?])).await?));
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_pending_controls:PendingControls.snapshot`
fn pending_controls_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let scope_1 = world.get(&this, "events.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world.get(&this, "pending").await?,
                            "items",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let prompt_id = part_5;
                let [part_7, part_8] = unpack(world, &part_6).await?;
                let route = part_7;
                let prompt = part_8;
                let active = {
                    let first_13 = Val::Bool(
                        contains(
                            world,
                            &world.get(&this, "remote_responders").await?,
                            &prompt_id,
                        )
                        .await?,
                    );
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        if equal(
                            world,
                            &item(world, &prompt, &text("kind")).await?,
                            &text("clarify"),
                        )
                        .await?
                        {
                            Val::Bool(
                                !(world
                                    .is_true(
                                        &world
                                            .call(
                                                &world.get(&route, "event").await?,
                                                "is_set",
                                                Args::default(),
                                            )
                                            .await?,
                                    )
                                    .await?),
                            )
                        } else {
                            Val::Bool({
                                let mut found_9 = false;
                                let mut each_11 = Each::of(
                                    world,
                                    &call(
                                        world,
                                        "gateway.session_pending_controls:list_gateway_approvals",
                                        Args::new([route.clone()]),
                                    )
                                    .await?,
                                )
                                .await?;
                                'search_10: while let Some(thing_12) = each_11.next(world).await? {
                                    let p = thing_12;
                                    if (equal(
                                        world,
                                        &item(world, &p, &text("request_id")).await?,
                                        &prompt_id,
                                    )
                                    .await?)
                                    {
                                        found_9 = true;
                                        break 'search_10;
                                    }
                                }
                                found_9
                            })
                        }
                    }
                };
                if (!equal(
                    world,
                    &item(world, &prompt, &text("execution_generation")).await?,
                    &generation,
                )
                .await?)
                    || !world.is_true(&active).await?
                {
                    remove_item(world, &world.get(&this, "pending").await?, &prompt_id).await?;
                    world
                        .call(
                            &world.get(&this, "remote_responders").await?,
                            "pop",
                            Args::new([prompt_id.clone(), Val::None]),
                        )
                        .await?;
                    world
                        .call(
                            &world.get(&this, "events").await?,
                            "publish",
                            Args::new([session_id.clone(), {
                                let new_14 = NewDict::default();
                                new_14.put(text("prompt_id"), prompt_id.clone());
                                new_14.put(
                                    text("execution_generation"),
                                    item(world, &prompt, &text("execution_generation")).await?,
                                );
                                new_14.done()
                            }])
                            .with(
                                "event_type",
                                op(
                                    world,
                                    Op::Add,
                                    &item(world, &prompt, &text("kind")).await?,
                                    &text(".settled"),
                                )
                                .await?,
                            ),
                        )
                        .await?;
                }
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:tuple",
                    Args::new([list({
                        let mut all_15 = Vec::new();
                        let mut each_16 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.get(&this, "pending").await?,
                                    "values",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_17) = each_16.next(world).await? {
                            let [part_18, part_19] = unpack(world, &thing_17).await?;
                            let _unused = part_18;
                            let prompt_2 = part_19;
                            all_15.push(
                                call(
                                    world,
                                    "gateway.session_pending_controls:_remaining",
                                    Args::new([call(
                                        world,
                                        "gateway.session_pending_controls:deepcopy",
                                        Args::new([prompt_2.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            );
                        }
                        all_15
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

/// `gateway.session_pending_controls:PendingControls.respond`
fn pending_controls_respond(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        let prompt_id = locals.take("prompt_id");
        let response = locals.take("response");
        let kind = locals.take("kind");
        let scope_1 = world.get(&this, "events.lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this,
                    "snapshot",
                    Args::new([session_id.clone(), generation.clone()]),
                )
                .await?;
            let entry = world
                .call(
                    &world.get(&this, "pending").await?,
                    "get",
                    Args::new([prompt_id.clone()]),
                )
                .await?;
            if entry.is_none() {
                return Ok(Flow::Return({
                    let new_3 = NewDict::default();
                    new_3.put(text("status"), text("already_resolved"));
                    new_3.put(text("prompt_id"), prompt_id.clone());
                    new_3.done()
                }));
            }
            let [part_4, part_5] = unpack(world, &entry).await?;
            let route = part_4;
            let prompt = part_5;
            if !equal(world, &item(world, &prompt, &text("kind")).await?, &kind).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_pending_controls:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            if contains(
                world,
                &world.get(&this, "remote_responders").await?,
                &prompt_id,
            )
            .await?
            {
                let field = if equal(world, &kind, &text("clarify")).await? {
                    text("answer")
                } else {
                    text("choice")
                };
                if !(world
                    .is_instance(&response, &world.name("builtins:dict")?)
                    .await?)
                    || (!equal(
                        world,
                        &call(world, "builtins:set", Args::new([response.clone()])).await?,
                        &set(world, vec![field.clone()]).await?,
                    )
                    .await?)
                    || !(world
                        .is_instance(
                            &item(world, &response, &field).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?)
                    || (ordered(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([item(world, &response, &field).await?]),
                        )
                        .await?,
                        &Val::Int(16_384),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?)
                    || ((equal(world, &kind, &text("approval")).await?)
                        && (!contains(
                            world,
                            &item(world, &prompt, &text("choices")).await?,
                            &item(world, &response, &field).await?,
                        )
                        .await?))
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_pending_controls:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &item(
                            world,
                            &world.get(&this, "remote_responders").await?,
                            &prompt_id,
                        )
                        .await?,
                        "__call__",
                        Args::new([
                            kind.clone(),
                            prompt_id.clone(),
                            item(world, &response, &field).await?,
                        ]),
                    )
                    .await?;
                remove_item(
                    world,
                    &world.get(&this, "remote_responders").await?,
                    &prompt_id,
                )
                .await?;
                remove_item(world, &world.get(&this, "pending").await?, &prompt_id).await?;
                world
                    .call(
                        &world.get(&this, "events").await?,
                        "publish",
                        Args::new([session_id.clone(), {
                            let new_6 = NewDict::default();
                            new_6.put(text("prompt_id"), prompt_id.clone());
                            new_6.put(text("execution_generation"), generation.clone());
                            new_6.done()
                        }])
                        .with(
                            "event_type",
                            op(world, Op::Add, &kind, &text(".settled")).await?,
                        ),
                    )
                    .await?;
                return Ok(Flow::Return({
                    let new_7 = NewDict::default();
                    new_7.put(text("status"), text("resolved"));
                    new_7.put(text("prompt_id"), prompt_id.clone());
                    new_7.done()
                }));
            }
            let mut resolved = Val::None;
            if equal(world, &kind, &text("clarify")).await? {
                let skipped = world.look_up("approval.clarify_gateway:SKIPPED").await?;
                let resolve_gateway_clarify = world
                    .look_up("approval.clarify_gateway:resolve_gateway_clarify")
                    .await?;
                if !(world
                    .is_instance(&response, &world.name("builtins:dict")?)
                    .await?)
                    || (!equal(
                        world,
                        &call(world, "builtins:set", Args::new([response.clone()])).await?,
                        &set(world, vec![text("answer")]).await?,
                    )
                    .await?)
                    || !(world
                        .is_instance(
                            &item(world, &response, &text("answer")).await?,
                            &world.name("builtins:str")?,
                        )
                        .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_pending_controls:AuthorityRefusal",
                            Args::new([text("invalid_params")]),
                        )
                        .await?,
                    )
                    .await);
                }
                resolved = world
                    .call(
                        &resolve_gateway_clarify,
                        "__call__",
                        Args::new([
                            prompt_id.clone(),
                            if world
                                .is_true(
                                    &world
                                        .call(
                                            &item(world, &response, &text("answer")).await?,
                                            "strip",
                                            Args::default(),
                                        )
                                        .await?,
                                )
                                .await?
                            {
                                item(world, &response, &text("answer")).await?
                            } else {
                                skipped.clone()
                            },
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &this,
                        "snapshot",
                        Args::new([session_id.clone(), generation.clone()]),
                    )
                    .await?;
                return Ok(Flow::Return({
                    let new_8 = NewDict::default();
                    new_8.put(
                        text("status"),
                        if world.is_true(&resolved).await? {
                            text("resolved")
                        } else {
                            text("already_resolved")
                        },
                    );
                    new_8.put(text("prompt_id"), prompt_id.clone());
                    new_8.done()
                }));
            }
            if !(world
                .is_instance(&response, &world.name("builtins:dict")?)
                .await?)
                || (!equal(
                    world,
                    &call(world, "builtins:set", Args::new([response.clone()])).await?,
                    &set(world, vec![text("choice")]).await?,
                )
                .await?)
                || (!contains(
                    world,
                    &item(world, &prompt, &text("choices")).await?,
                    &item(world, &response, &text("choice")).await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_pending_controls:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            resolved = call(
                world,
                "gateway.session_pending_controls:resolve_gateway_approval",
                Args::new([
                    route.clone(),
                    item(world, &response, &text("choice")).await?,
                ])
                .with("request_id", prompt_id.clone()),
            )
            .await?;
            world
                .call(
                    &this,
                    "snapshot",
                    Args::new([session_id.clone(), generation.clone()]),
                )
                .await?;
            return Ok(Flow::Return({
                let new_9 = NewDict::default();
                new_9.put(
                    text("status"),
                    if world.is_true(&resolved).await? {
                        text("resolved")
                    } else {
                        text("already_resolved")
                    },
                );
                new_9.put(text("prompt_id"), prompt_id.clone());
                new_9.done()
            }));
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
    code!("gateway.session_pending_controls:_stamps", stamps),
    code!(
        "gateway.session_pending_controls:PendingControls.settle_restored",
        pending_controls_settle_restored
    ),
    code!(
        "gateway.session_pending_controls:PendingControls.register",
        pending_controls_register
    ),
    code!(
        "gateway.session_pending_controls:PendingControls.register_clarify",
        pending_controls_register_clarify
    ),
    code!(
        "gateway.session_pending_controls:PendingControls.waiting_kinds",
        pending_controls_waiting_kinds
    ),
    code!(
        "gateway.session_pending_controls:PendingControls.snapshot",
        pending_controls_snapshot
    ),
    code!(
        "gateway.session_pending_controls:PendingControls.respond",
        pending_controls_respond
    ),
];
