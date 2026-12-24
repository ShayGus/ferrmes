//! `persistence.authority.runtime` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.authority.runtime:_text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&value).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &Val::Int(1024),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `persistence.authority.runtime:_reasoning_level`
fn reasoning_level(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let effort = world
            .call(
                &world.call(&value, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            (contains(
                world,
                &set(world, vec![text("none"), text("false"), text("disabled")]).await?,
                &effort,
            )
            .await?)
                || (contains(
                    world,
                    &world
                        .look_up("persistence.authority.runtime:_REASONING_EFFORTS")
                        .await?,
                    &effort,
                )
                .await?),
        ))
    })
}

/// `persistence.authority.runtime:mutation_receipt_key`
fn mutation_receipt_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let request_id = locals.take("request_id");
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let expected_revision = locals.take("expected_revision");
        let expected_generation = locals.take("expected_generation");
        let key = op(
            world,
            Op::Add,
            &text("gateway.mutation.v1."),
            &call(
                world,
                "persistence.authority.runtime:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.clone())
                    .with("payload", {
                        let new_1 = NewDict::default();
                        new_1.put(text("principal"), principal_id.clone());
                        new_1.put(text("request"), request_id.clone());
                        new_1.done()
                    }),
            )
            .await?,
        )
        .await?;
        let fingerprint = {
            let new_2 = NewDict::default();
            new_2.put(text("operation"), operation.clone());
            new_2.put(text("payload"), payload.clone());
            new_2.put(text("expected_revision"), expected_revision.clone());
            new_2.done()
        };
        if !expected_generation.is_none() {
            put_item(
                world,
                &fingerprint,
                &text("expected_generation"),
                expected_generation.clone(),
            )
            .await?;
        }
        Ok(Val::tuple([
            key.clone(),
            call(
                world,
                "persistence.authority.runtime:admission_fingerprint",
                Args::default()
                    .with("canonical_target", session_id.clone())
                    .with("payload", fingerprint.clone()),
            )
            .await?,
        ]))
    })
}

/// `persistence.authority.runtime:chat_pick_key`
fn chat_pick_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let principal_id = locals.take("principal_id");
        let session_id = locals.take("session_id");
        let params = locals.take("params");
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                principal_id.clone(),
                session_id.clone(),
                world.get(&params, "request_id").await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            call(
                world,
                "persistence.authority.runtime:_text",
                Args::new([value.clone()]),
            )
            .await?;
        }
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                world.get(&params, "expected_revision").await?,
                world.get(&params, "expected_generation").await?,
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let fence = thing_4;
            if (!is_same(
                &call(world, "builtins:type", Args::new([fence.clone()])).await?,
                &world.name("builtins:int")?,
            )) || (ordered(world, &fence, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.authority.runtime:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let payload = call(
            world,
            "json:loads",
            Args::new([call(
                world,
                "persistence.authority.runtime:canonical_json",
                Args::new([world.get(&params, "payload").await?]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "persistence.authority.runtime:mutation_receipt_key",
            Args::new([
                principal_id.clone(),
                session_id.clone(),
                world.get(&params, "request_id").await?,
            ])
            .with("operation", world.get(&params, "operation").await?)
            .with("payload", payload.clone())
            .with(
                "expected_revision",
                world.get(&params, "expected_revision").await?,
            )
            .with(
                "expected_generation",
                world.get(&params, "expected_generation").await?,
            ),
        )
        .await
    })
}

/// `persistence.authority.runtime:_Command.payload`
fn command_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &world.get(&this, "_keys").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(!call(
                    world,
                    "builtins:getattr",
                    Args::new([this.clone(), key.clone()]),
                )
                .await?
                .is_none())
                {
                    continue;
                }
                new_1.put(
                    key.clone(),
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([this.clone(), key.clone()]),
                    )
                    .await?,
                );
            }
            new_1.done()
        })
    })
}

/// `persistence.authority.runtime:Branch.payload`
fn branch_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let out = NewDict::default().done();
        if !world.get(&this, "title").await?.is_none() {
            put_item(
                world,
                &out,
                &text("title"),
                world.get(&this, "title").await?,
            )
            .await?;
        }
        if !world.get(&this, "through_message_id").await?.is_none() {
            put_item(
                world,
                &out,
                &text("through_message_id"),
                world.get(&this, "through_message_id").await?,
            )
            .await?;
        }
        if !world.get(&this, "mcp_servers_fingerprint").await?.is_none() {
            put_item(world, &out, &text("mcp_servers"), {
                let new_1 = NewDict::default();
                new_1.put(
                    text("fingerprint"),
                    world.get(&this, "mcp_servers_fingerprint").await?,
                );
                new_1.done()
            })
            .await?;
        }
        Ok(out.clone())
    })
}

/// `persistence.authority.runtime:ReasoningPick.payload`
fn reasoning_pick_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("effort"), world.get(&this, "effort").await?);
            new_1.done()
        })
    })
}

/// `persistence.authority.runtime:EditorMcp.payload`
fn editor_mcp_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("mcp_servers"), {
                let new_2 = NewDict::default();
                new_2.put(text("fingerprint"), world.get(&this, "fingerprint").await?);
                new_2.done()
            });
            new_1.done()
        })
    })
}

/// `persistence.authority.runtime:Import.payload`
fn import_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("sessions"),
                list({
                    let mut all_2 = Vec::new();
                    let mut each_3 = Each::of(world, &world.get(&this, "sessions").await?).await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let item_ = thing_4;
                        all_2.push(call(world, "builtins:dict", Args::new([item_.clone()])).await?);
                    }
                    all_2
                }),
            );
            new_1.done()
        })
    })
}

/// `persistence.authority.runtime:ProjectMembership.__post_init__`
fn project_membership_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(world, &world.get(&this, "state").await?, &text("assigned")).await? {
            if (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&this, "project_id").await?]),
                )
                .await?,
                &world.name("builtins:str")?,
            )) || !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "project_id").await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                || (ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&this, "project_id").await?]),
                    )
                    .await?,
                    &Val::Int(256),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.authority.runtime:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        } else if contains(
            world,
            &set(world, vec![text("detached"), text("auto")]).await?,
            &world.get(&this, "state").await?,
        )
        .await?
        {
            if !world.get(&this, "project_id").await?.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.authority.runtime:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
        } else {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.runtime:ProjectMembership.to_wire`
fn project_membership_to_wire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if equal(world, &world.get(&this, "state").await?, &text("assigned")).await? {
                {
                    let new_1 = NewDict::default();
                    new_1.put(text("state"), world.get(&this, "state").await?);
                    new_1.put(text("project_id"), world.get(&this, "project_id").await?);
                    new_1.done()
                }
            } else {
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("state"), world.get(&this, "state").await?);
                    new_2.done()
                }
            },
        )
    })
}

/// `persistence.authority.runtime:ProjectMembership.stored_value`
fn project_membership_stored_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        if equal(world, &world.get(&this, "state").await?, &text("assigned")).await? {
            return world.get(&this, "project_id").await;
        }
        Ok(
            if equal(world, &world.get(&this, "state").await?, &text("detached")).await? {
                text("")
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.authority.runtime:parse_project_membership`
fn parse_project_membership(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(
                &value,
                &world
                    .look_up("persistence.authority.runtime:ProjectMembership")
                    .await?,
            )
            .await?
        {
            return Ok(value.clone());
        }
        if !(world
            .is_instance(
                &value,
                &world
                    .look_up("persistence.authority.runtime:Mapping")
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let state = world
            .call(&value, "get", Args::new([text("state")]))
            .await?;
        if equal(world, &state, &text("assigned")).await? {
            if (!equal(
                world,
                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                &set(world, vec![text("state"), text("project_id")]).await?,
            )
            .await?)
                || (!is_same(
                    &call(
                        world,
                        "builtins:type",
                        Args::new([item(world, &value, &text("project_id")).await?]),
                    )
                    .await?,
                    &world.name("builtins:str")?,
                ))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.authority.runtime:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.authority.runtime:ProjectMembership",
                Args::default().with("state", text("assigned")).with(
                    "project_id",
                    item(world, &value, &text("project_id")).await?,
                ),
            )
            .await;
        }
        if contains(
            world,
            &set(world, vec![text("detached"), text("auto")]).await?,
            &state,
        )
        .await?
        {
            if !equal(
                world,
                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                &set(world, vec![text("state")]).await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "persistence.authority.runtime:AuthorityRefusal",
                        Args::new([text("invalid_params")]),
                    )
                    .await?,
                )
                .await);
            }
            return call(
                world,
                "persistence.authority.runtime:ProjectMembership",
                Args::default().with("state", state.clone()),
            )
            .await;
        }
        return Err(raised(
            world,
            &call(
                world,
                "persistence.authority.runtime:AuthorityRefusal",
                Args::new([text("invalid_params")]),
            )
            .await?,
        )
        .await);
    })
}

/// `persistence.authority.runtime:Sidebar.payload`
fn sidebar_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let out = world
            .call(
                &world
                    .look_up("persistence.authority.runtime:_Command")
                    .await?,
                "payload",
                Args::new([this.clone()]),
            )
            .await?;
        if !world.get(&this, "project_membership").await?.is_none() {
            put_item(
                world,
                &out,
                &text("project_membership"),
                world
                    .call(
                        &world.get(&this, "project_membership").await?,
                        "to_wire",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(out.clone())
    })
}

/// `persistence.authority.runtime:_editor_fingerprint`
fn editor_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:dict")?)
            .await?
            && (equal(
                world,
                &call(world, "builtins:set", Args::new([value.clone()])).await?,
                &set(world, vec![text("fingerprint")]).await?,
            )
            .await?)
            && world
                .is_instance(
                    &item(world, &value, &text("fingerprint")).await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            return item(world, &value, &text("fingerprint")).await;
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.runtime:_parse_model`
fn parse_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if (contains(world, &payload, &text("model")).await?)
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                        &set(
                            world,
                            vec![
                                text("model"),
                                text("provider"),
                                text("confirm"),
                                text("reasoning"),
                            ],
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?)
            && {
                let mut found_1 = true;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&payload, "values", Args::default()).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let v = thing_4;
                    if !(world.is_instance(&v, &world.name("builtins:str")?).await?
                        && world
                            .is_true(&world.call(&v, "strip", Args::default()).await?)
                            .await?)
                    {
                        found_1 = false;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            if (!contains(world, &payload, &text("reasoning")).await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "persistence.authority.runtime:_reasoning_level",
                            Args::new([item(world, &payload, &text("reasoning")).await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                return call(
                    world,
                    "persistence.authority.runtime:ModelPick",
                    Args::default().all_named(&payload, world).await?,
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.runtime:_parse_branch`
fn parse_branch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    &set(
                        world,
                        vec![
                            text("title"),
                            text("through_message_id"),
                            text("mcp_servers"),
                        ],
                    )
                    .await?,
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let fingerprint = if contains(world, &payload, &text("mcp_servers")).await? {
            call(
                world,
                "persistence.authority.runtime:_editor_fingerprint",
                Args::new([item(world, &payload, &text("mcp_servers")).await?]),
            )
            .await?
        } else {
            Val::None
        };
        if (contains(world, &payload, &text("mcp_servers")).await?) && fingerprint.is_none() {
            return Ok(Val::None);
        }
        if (contains(world, &payload, &text("title")).await?)
            && !(world
                .is_instance(
                    &item(world, &payload, &text("title")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let through = world
            .call(&payload, "get", Args::new([text("through_message_id")]))
            .await?;
        if (contains(world, &payload, &text("through_message_id")).await?)
            && !((is_same(
                &call(world, "builtins:type", Args::new([through.clone()])).await?,
                &world.name("builtins:int")?,
            )) && (ordered(world, &through, &Val::Int(0), std::cmp::Ordering::is_gt).await?))
        {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.authority.runtime:Branch",
            Args::default()
                .with(
                    "title",
                    world
                        .call(&payload, "get", Args::new([text("title")]))
                        .await?,
                )
                .with("through_message_id", through.clone())
                .with("mcp_servers_fingerprint", fingerprint.clone()),
        )
        .await
    })
}

/// `persistence.authority.runtime:_parse_policy`
fn parse_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        if (equal(world, &operation, &text("reasoning")).await?)
            && (equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("effort")]).await?,
            )
            .await?)
            && ((item(world, &payload, &text("effort")).await?.is_none())
                || (world
                    .is_instance(
                        &item(world, &payload, &text("effort")).await?,
                        &world.name("builtins:str")?,
                    )
                    .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "persistence.authority.runtime:_reasoning_level",
                                Args::new([item(world, &payload, &text("effort")).await?]),
                            )
                            .await?,
                        )
                        .await?))
        {
            return call(
                world,
                "persistence.authority.runtime:ReasoningPick",
                Args::new([item(world, &payload, &text("effort")).await?]),
            )
            .await;
        }
        if (equal(world, &operation, &text("workspace")).await?)
            && (equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("cwd")]).await?,
            )
            .await?)
            && world
                .is_instance(
                    &item(world, &payload, &text("cwd")).await?,
                    &world.name("builtins:str")?,
                )
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &item(world, &payload, &text("cwd")).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            return call(
                world,
                "persistence.authority.runtime:Workspace",
                Args::new([item(world, &payload, &text("cwd")).await?]),
            )
            .await;
        }
        let mut fingerprint = Val::None;
        if (equal(world, &operation, &text("editor_mcp")).await?)
            && (equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("mcp_servers")]).await?,
            )
            .await?)
            && (!{
                fingerprint = call(
                    world,
                    "persistence.authority.runtime:_editor_fingerprint",
                    Args::new([item(world, &payload, &text("mcp_servers")).await?]),
                )
                .await?;
                fingerprint.clone()
            }
            .is_none())
        {
            return call(
                world,
                "persistence.authority.runtime:EditorMcp",
                Args::new([fingerprint.clone()]),
            )
            .await;
        }
        if (equal(world, &operation, &text("edit_policy")).await?)
            && (equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("policy")]).await?,
            )
            .await?)
            && world
                .is_instance(
                    &item(world, &payload, &text("policy")).await?,
                    &world.name("builtins:str")?,
                )
                .await?
            && (contains(
                world,
                &set(
                    world,
                    vec![text("ask"), text("workspace_session"), text("session")],
                )
                .await?,
                &item(world, &payload, &text("policy")).await?,
            )
            .await?)
        {
            return call(
                world,
                "persistence.authority.runtime:EditPolicy",
                Args::new([item(world, &payload, &text("policy")).await?]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.runtime:_parse_compress`
fn parse_compress(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        if world
            .is_true(
                &op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                    &world
                        .call(
                            &world
                                .look_up("persistence.authority.runtime:_COMPRESS_FIELDS")
                                .await?,
                            "keys",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            )
            .await?
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&payload, "items", Args::default()).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let key = part_5;
                    let value = part_6;
                    if !is_same(
                        &call(world, "builtins:type", Args::new([value.clone()])).await?,
                        &item(
                            world,
                            &world
                                .look_up("persistence.authority.runtime:_COMPRESS_FIELDS")
                                .await?,
                            &key,
                        )
                        .await?,
                    ) {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Ok(Val::None);
        }
        if (contains(world, &payload, &text("keep_last")).await?)
            && !matches!(
                world
                    .call(&payload, "get", Args::new([text("partial")]))
                    .await?,
                Val::Bool(true)
            )
            && (ordered(
                world,
                &item(world, &payload, &text("keep_last")).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "persistence.authority.runtime:Compress",
            Args::default().all_named(&payload, world).await?,
        )
        .await
    })
}

/// `persistence.authority.runtime:_parse_transcript`
fn parse_transcript(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        if (equal(world, &operation, &text("reset")).await?) && !world.is_true(&payload).await? {
            return call(
                world,
                "persistence.authority.runtime:Reset",
                Args::default(),
            )
            .await;
        }
        if (equal(world, &operation, &text("delete")).await?)
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                        &set(world, vec![text("keep_pinned")]).await?,
                    )
                    .await?,
                )
                .await?)
            && (is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world
                        .call(
                            &payload,
                            "get",
                            Args::new([text("keep_pinned"), Val::Bool(false)]),
                        )
                        .await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ))
        {
            return call(
                world,
                "persistence.authority.runtime:Delete",
                Args::new([world
                    .call(&payload, "get", Args::new([text("keep_pinned")]))
                    .await?]),
            )
            .await;
        }
        if (equal(world, &operation, &text("import")).await?)
            && (equal(
                world,
                &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                &set(world, vec![text("sessions")]).await?,
            )
            .await?)
            && world
                .is_instance(
                    &item(world, &payload, &text("sessions")).await?,
                    &world.name("builtins:list")?,
                )
                .await?
        {
            return call(
                world,
                "persistence.authority.runtime:Import",
                Args::new([call(
                    world,
                    "builtins:tuple",
                    Args::new([item(world, &payload, &text("sessions")).await?]),
                )
                .await?]),
            )
            .await;
        }
        let target = world
            .call(&payload, "get", Args::new([text("target_message_id")]))
            .await?;
        if (equal(world, &operation, &text("rewind")).await?)
            && (contains(world, &payload, &text("target_message_id")).await?)
            && !(world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                        &set(
                            world,
                            vec![
                                text("target_message_id"),
                                text("preserve_compaction_handoff"),
                            ],
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?)
            && (is_same(
                &call(world, "builtins:type", Args::new([target.clone()])).await?,
                &world.name("builtins:int")?,
            ))
            && (ordered(world, &target, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            && (is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world
                        .call(
                            &payload,
                            "get",
                            Args::new([text("preserve_compaction_handoff"), Val::Bool(false)]),
                        )
                        .await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ))
        {
            return call(
                world,
                "persistence.authority.runtime:Rewind",
                Args::new([
                    target.clone(),
                    world
                        .call(
                            &payload,
                            "get",
                            Args::new([text("preserve_compaction_handoff")]),
                        )
                        .await?,
                ]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.runtime:_parse_metadata`
fn parse_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        let required = {
            let new_1 = NewDict::default();
            new_1.put(text("rename"), set(world, vec![text("title")]).await?);
            new_1.put(text("archive"), set(world, vec![text("archived")]).await?);
            new_1.done()
        };
        let allowed_sidebar = op(
            world,
            Op::Or,
            &world
                .call(
                    &world
                        .look_up("persistence.authority.runtime:METADATA_FIELDS")
                        .await?,
                    "keys",
                    Args::default(),
                )
                .await?,
            &set(world, vec![text("project_membership")]).await?,
        )
        .await?;
        let mut valid = Val::None;
        if equal(world, &operation, &text("sidebar")).await? {
            valid = {
                let first_2 = call(world, "builtins:bool", Args::new([payload.clone()])).await?;
                if world.is_true(&first_2).await? {
                    Val::Bool(
                        !(world
                            .is_true(
                                &op(
                                    world,
                                    Op::Sub,
                                    &call(world, "builtins:set", Args::new([payload.clone()]))
                                        .await?,
                                    &allowed_sidebar,
                                )
                                .await?,
                            )
                            .await?),
                    )
                } else {
                    first_2
                }
            };
        } else if (equal(world, &operation, &text("rename")).await?)
            && (contains(world, &payload, &text("voice_chat")).await?)
        {
            valid = {
                let first_5 = Val::Bool(
                    equal(
                        world,
                        &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                        &set(world, vec![text("title"), text("voice_chat")]).await?,
                    )
                    .await?,
                );
                if world.is_true(&first_5).await? {
                    {
                        let first_4 = Val::Bool(matches!(
                            item(world, &payload, &text("voice_chat")).await?,
                            Val::Bool(true)
                        ));
                        if world.is_true(&first_4).await? {
                            {
                                let first_3 = Val::Bool(
                                    world
                                        .is_instance(
                                            &item(world, &payload, &text("title")).await?,
                                            &world.name("builtins:str")?,
                                        )
                                        .await?,
                                );
                                if world.is_true(&first_3).await? {
                                    Val::Bool(
                                        !equal(
                                            world,
                                            &world
                                                .call(
                                                    &item(world, &payload, &text("title")).await?,
                                                    "strip",
                                                    Args::default(),
                                                )
                                                .await?,
                                            &text(""),
                                        )
                                        .await?,
                                    )
                                } else {
                                    first_3
                                }
                            }
                        } else {
                            first_4
                        }
                    }
                } else {
                    first_5
                }
            };
        } else {
            valid = Val::Bool(
                (contains(world, &required, &operation).await?)
                    && (equal(
                        world,
                        &call(world, "builtins:set", Args::new([payload.clone()])).await?,
                        &item(world, &required, &operation).await?,
                    )
                    .await?),
            );
        }
        if !world.is_true(&valid).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let membership = if contains(world, &payload, &text("project_membership")).await? {
            call(
                world,
                "persistence.authority.runtime:parse_project_membership",
                Args::new([item(world, &payload, &text("project_membership")).await?]),
            )
            .await?
        } else {
            Val::None
        };
        let scalars = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &world.call(&payload, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let key = part_9;
                let value = part_10;
                if !(!contains(
                    world,
                    &set(world, vec![text("project_membership"), text("voice_chat")]).await?,
                    &key,
                )
                .await?)
                {
                    continue;
                }
                new_6.put(key.clone(), value.clone());
            }
            new_6.done()
        };
        if {
            let mut found_11 = false;
            let mut each_13 = Each::of(
                world,
                &world.call(&scalars, "items", Args::default()).await?,
            )
            .await?;
            'search_12: while let Some(thing_14) = each_13.next(world).await? {
                let [part_15, part_16] = unpack(world, &thing_14).await?;
                let key = part_15;
                let value = part_16;
                if !is_same(
                    &call(world, "builtins:type", Args::new([value.clone()])).await?,
                    &item(
                        world,
                        &world
                            .look_up("persistence.authority.runtime:METADATA_FIELDS")
                            .await?,
                        &key,
                    )
                    .await?,
                ) {
                    found_11 = true;
                    break 'search_12;
                }
            }
            found_11
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if equal(world, &operation, &text("rename")).await? {
            return call(
                world,
                "persistence.authority.runtime:Rename",
                Args::new([
                    item(world, &scalars, &text("title")).await?,
                    world
                        .call(&payload, "get", Args::new([text("voice_chat")]))
                        .await?,
                ]),
            )
            .await;
        }
        if equal(world, &operation, &text("archive")).await? {
            return call(
                world,
                "persistence.authority.runtime:Archive",
                Args::new([item(world, &scalars, &text("archived")).await?]),
            )
            .await;
        }
        call(
            world,
            "persistence.authority.runtime:Sidebar",
            Args::default()
                .all_named(&scalars, world)
                .await?
                .with("project_membership", membership.clone()),
        )
        .await
    })
}

/// `persistence.authority.runtime:parse_mutation`
fn parse_mutation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let operation = locals.take("operation");
        let payload = locals.take("payload");
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_instance(&operation, &world.name("builtins:str")?)
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "persistence.authority.runtime:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        let parser = world
            .call(
                &world
                    .look_up("persistence.authority.runtime:_PARSERS")
                    .await?,
                "get",
                Args::new([operation.clone()]),
            )
            .await?;
        let parsed = if !parser.is_none() {
            world
                .call(
                    &parser,
                    "__call__",
                    Args::new([operation.clone(), payload.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(if !parsed.is_none() {
            parsed.clone()
        } else {
            call(
                world,
                "persistence.authority.runtime:_parse_metadata",
                Args::new([operation.clone(), payload.clone()]),
            )
            .await?
        })
    })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.begin_epoch`
fn session_runtime_repository_begin_epoch(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.prepare_mutation`
fn session_runtime_repository_prepare_mutation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.mutate`
fn session_runtime_repository_mutate(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.defer_model_pick`
fn session_runtime_repository_defer_model_pick(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.forget_deferred_pick`
fn session_runtime_repository_forget_deferred_pick(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.mark_deferred_pick_asked`
fn session_runtime_repository_mark_deferred_pick_asked(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.replace_deferred_pick`
fn session_runtime_repository_replace_deferred_pick(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.commit_chat_pick`
fn session_runtime_repository_commit_chat_pick(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.commit_refreshed_policy`
fn session_runtime_repository_commit_refreshed_policy(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.store_viewer_close`
fn session_runtime_repository_store_viewer_close(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.forget_viewer_close`
fn session_runtime_repository_forget_viewer_close(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.forget_finished_viewer_closes`
fn session_runtime_repository_forget_finished_viewer_closes(
    _: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.end_unless_ledger_busy`
fn session_runtime_repository_end_unless_ledger_busy(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.end_after_settlement`
fn session_runtime_repository_end_after_settlement(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.current_epoch`
fn session_runtime_repository_current_epoch(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.has_mutation_receipt`
fn session_runtime_repository_has_mutation_receipt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.deferred_pick`
fn session_runtime_repository_deferred_pick(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.prepare_chat_pick`
fn session_runtime_repository_prepare_chat_pick(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.policy_picks`
fn session_runtime_repository_policy_picks(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.retired_session`
fn session_runtime_repository_retired_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.first_generation`
fn session_runtime_repository_first_generation(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.expiring_retirements`
fn session_runtime_repository_expiring_retirements(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.viewer_close`
fn session_runtime_repository_viewer_close(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.viewer_closes`
fn session_runtime_repository_viewer_closes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.pending_ledger_status`
fn session_runtime_repository_pending_ledger_status(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.runtime:SessionRuntimeRepository.delete_footprint`
fn session_runtime_repository_delete_footprint(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!("persistence.authority.runtime:_text", text_),
    code!(
        "persistence.authority.runtime:_reasoning_level",
        reasoning_level
    ),
    code!(
        "persistence.authority.runtime:mutation_receipt_key",
        mutation_receipt_key
    ),
    code!("persistence.authority.runtime:chat_pick_key", chat_pick_key),
    code!(
        "persistence.authority.runtime:_Command.payload",
        command_payload
    ),
    code!(
        "persistence.authority.runtime:Branch.payload",
        branch_payload
    ),
    code!(
        "persistence.authority.runtime:ReasoningPick.payload",
        reasoning_pick_payload
    ),
    code!(
        "persistence.authority.runtime:EditorMcp.payload",
        editor_mcp_payload
    ),
    code!(
        "persistence.authority.runtime:Import.payload",
        import_payload
    ),
    code!(
        "persistence.authority.runtime:ProjectMembership.__post_init__",
        project_membership_post_init
    ),
    code!(
        "persistence.authority.runtime:ProjectMembership.to_wire",
        project_membership_to_wire
    ),
    code!(
        "persistence.authority.runtime:ProjectMembership.stored_value",
        project_membership_stored_value
    ),
    code!(
        "persistence.authority.runtime:parse_project_membership",
        parse_project_membership
    ),
    code!(
        "persistence.authority.runtime:Sidebar.payload",
        sidebar_payload
    ),
    code!(
        "persistence.authority.runtime:_editor_fingerprint",
        editor_fingerprint
    ),
    code!("persistence.authority.runtime:_parse_model", parse_model),
    code!("persistence.authority.runtime:_parse_branch", parse_branch),
    code!("persistence.authority.runtime:_parse_policy", parse_policy),
    code!(
        "persistence.authority.runtime:_parse_compress",
        parse_compress
    ),
    code!(
        "persistence.authority.runtime:_parse_transcript",
        parse_transcript
    ),
    code!(
        "persistence.authority.runtime:_parse_metadata",
        parse_metadata
    ),
    code!(
        "persistence.authority.runtime:parse_mutation",
        parse_mutation
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.begin_epoch",
        session_runtime_repository_begin_epoch
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.prepare_mutation",
        session_runtime_repository_prepare_mutation
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.mutate",
        session_runtime_repository_mutate
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.defer_model_pick",
        session_runtime_repository_defer_model_pick
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.forget_deferred_pick",
        session_runtime_repository_forget_deferred_pick
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.mark_deferred_pick_asked",
        session_runtime_repository_mark_deferred_pick_asked
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.replace_deferred_pick",
        session_runtime_repository_replace_deferred_pick
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.commit_chat_pick",
        session_runtime_repository_commit_chat_pick
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.commit_refreshed_policy",
        session_runtime_repository_commit_refreshed_policy
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.store_viewer_close",
        session_runtime_repository_store_viewer_close
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.forget_viewer_close",
        session_runtime_repository_forget_viewer_close
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.forget_finished_viewer_closes",
        session_runtime_repository_forget_finished_viewer_closes
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.end_unless_ledger_busy",
        session_runtime_repository_end_unless_ledger_busy
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.end_after_settlement",
        session_runtime_repository_end_after_settlement
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.current_epoch",
        session_runtime_repository_current_epoch
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.has_mutation_receipt",
        session_runtime_repository_has_mutation_receipt
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.deferred_pick",
        session_runtime_repository_deferred_pick
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.prepare_chat_pick",
        session_runtime_repository_prepare_chat_pick
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.policy_picks",
        session_runtime_repository_policy_picks
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.retired_session",
        session_runtime_repository_retired_session
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.first_generation",
        session_runtime_repository_first_generation
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.expiring_retirements",
        session_runtime_repository_expiring_retirements
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.viewer_close",
        session_runtime_repository_viewer_close
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.viewer_closes",
        session_runtime_repository_viewer_closes
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.pending_ledger_status",
        session_runtime_repository_pending_ledger_status
    ),
    code!(
        "persistence.authority.runtime:SessionRuntimeRepository.delete_footprint",
        session_runtime_repository_delete_footprint
    ),
];
