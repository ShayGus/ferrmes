//! `persistence.authority.bindings` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.authority.bindings:local_session_id`
fn local_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_id = locals.take("profile_id");
        let principal_id = locals.take("principal_id");
        let request_id = locals.take("request_id");
        let identity = call(
            world,
            "json:dumps",
            Args::new([list(vec![
                profile_id.clone(),
                principal_id.clone(),
                request_id.clone(),
            ])])
            .with("separators", Val::tuple([text(","), text(":")])),
        )
        .await?;
        call(
            world,
            "persistence.authority.bindings:SessionId",
            Args::new([op(
                world,
                Op::Add,
                &text("local-"),
                &world
                    .call(
                        &call(
                            world,
                            "hashlib:sha256",
                            Args::new([world.call(&identity, "encode", Args::default()).await?]),
                        )
                        .await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?,
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.authority.bindings:cron_request_id`
fn cron_request_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let execution_id = locals.take("execution_id");
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .look_up("persistence.authority.bindings:CRON_REQUEST_PREFIX")
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1 += &shown(world, &job_id, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &execution_id, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `persistence.authority.bindings:cron_run_from_request`
fn cron_run_from_request(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_id = locals.take("request_id");
        let mut job_id = locals.take("job_id");
        if !(world
            .is_instance(&request_id, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &request_id,
                            "startswith",
                            Args::new([world
                                .look_up("persistence.authority.bindings:CRON_REQUEST_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let mut execution_id = Val::None;
        if job_id.is_none() {
            let rest = item(
                world,
                &request_id,
                &slice(
                    world,
                    call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up("persistence.authority.bindings:CRON_REQUEST_PREFIX")
                            .await?]),
                    )
                    .await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
            if !equal(
                world,
                &world.call(&rest, "count", Args::new([text(":")])).await?,
                &Val::Int(1),
            )
            .await?
            {
                return Ok(Val::None);
            }
            let [part_1, part_2, part_3] = unpack(
                world,
                &world
                    .call(&rest, "partition", Args::new([text(":")]))
                    .await?,
            )
            .await?;
            job_id = part_1;
            let _unused = part_2;
            execution_id = part_3;
        } else {
            let prefix = call(
                world,
                "persistence.authority.bindings:cron_request_id",
                Args::new([job_id.clone(), text("")]),
            )
            .await?;
            execution_id = if world
                .is_true(
                    &world
                        .call(&request_id, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                item(
                    world,
                    &request_id,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?
            } else {
                text("")
            };
        }
        Ok(
            if world.is_true(&job_id).await? && world.is_true(&execution_id).await? {
                Val::tuple([job_id.clone(), execution_id.clone()])
            } else {
                Val::None
            },
        )
    })
}

/// `persistence.authority.bindings:legacy_cron_run_job`
fn legacy_cron_run_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let match_ = world
            .call(
                &world
                    .look_up("persistence.authority.bindings:_LEGACY_CRON_RUN_ID")
                    .await?,
                "match",
                Args::new([call(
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
                .await?]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `persistence.authority.bindings:api_generation_id`
fn api_generation_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let generation = locals.take("generation");
        if !world.is_true(&generation).await? {
            return call(
                world,
                "persistence.authority.bindings:SessionId",
                Args::new([session_id.clone()]),
            )
            .await;
        }
        call(
            world,
            "persistence.authority.bindings:SessionId",
            Args::new([op(
                world,
                Op::Add,
                &text("api-"),
                &item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hashlib:sha256",
                                Args::new([world
                                    .call(
                                        &{
                                            let mut shown_1 = String::new();
                                            shown_1 += &shown(world, &session_id, ' ', "").await?;
                                            shown_1.push_str("\u{0}");
                                            shown_1 += &shown(world, &generation, ' ', "").await?;
                                            Val::from(shown_1)
                                        },
                                        "encode",
                                        Args::default(),
                                    )
                                    .await?]),
                            )
                            .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(16), Val::None).await?,
                )
                .await?,
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.authority.bindings:room_session_id`
fn room_session_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let generation = locals.take("generation");
        let seed = op(
            world,
            Op::Add,
            &world
                .call(&text("\u{0}"), "join", Args::new([identity.clone()]))
                .await?,
            &if world.is_true(&generation).await? {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("\u{0}");
                    shown_1 += &shown(world, &generation, ' ', "").await?;
                    Val::from(shown_1)
                }
            } else {
                text("")
            },
        )
        .await?;
        call(
            world,
            "persistence.authority.bindings:SessionId",
            Args::new([op(
                world,
                Op::Add,
                &text("room_"),
                &item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hashlib:sha256",
                                Args::new([world.call(&seed, "encode", Args::default()).await?]),
                            )
                            .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(32), Val::None).await?,
                )
                .await?,
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.authority.bindings:generation_request_id`
fn generation_request_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_request_id = locals.take("base_request_id");
        let generation = locals.take("generation");
        Ok(if equal(world, &generation, &Val::Int(0)).await? {
            base_request_id.clone()
        } else {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &base_request_id, ' ', "").await?;
                shown_1.push_str(":");
                shown_1 += &shown(world, &generation, ' ', "").await?;
                Val::from(shown_1)
            }
        })
    })
}

/// `persistence.authority.bindings:_require_iso`
fn require_iso(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let field_name = locals.take("field_name");
        let record = locals.take("record");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &record, ' ', "").await?;
                        shown_1.push_str(".entry[");
                        shown_1 += &shown(world, &field_name, 'r', "").await?;
                        shown_1.push_str("] must be an ISO-8601 string");
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let mut done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("persistence.authority.bindings:datetime")
                        .await?,
                    "fromisoformat",
                    Args::new([value.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4 += &shown(world, &record, ' ', "").await?;
                                shown_4.push_str(".entry[");
                                shown_4 += &shown(world, &field_name, 'r', "").await?;
                                shown_4.push_str("] is not ISO-8601: ");
                                shown_4 += &shown(world, &value, 'r', "").await?;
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
        done_2?;
        Ok(Val::None)
    })
}

/// `persistence.authority.bindings:_require_text`
fn require_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let names = locals.take("names");
        let optional = locals.take("optional");
        let mut each_1 = Each::of(world, &names).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            let value = call(
                world,
                "builtins:getattr",
                Args::new([record.clone(), name.clone()]),
            )
            .await?;
            if world.is_true(&optional).await? && value.is_none() {
                continue;
            }
            if !(world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?)
                || !world.is_true(&value).await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([op(
                            world,
                            Op::Add,
                            &{
                                let mut shown_3 = String::new();
                                shown_3 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([record.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_3.push_str(".");
                                shown_3 += &shown(world, &name, ' ', "").await?;
                                shown_3.push_str(" must be a non-empty string");
                                Val::from(shown_3)
                            },
                            &if world.is_true(&optional).await? {
                                text(" or None")
                            } else {
                                text("")
                            },
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.bindings:NewSessionBinding.__post_init__`
fn new_session_binding_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.authority.bindings:_require_text",
            Args::new([
                this.clone(),
                Val::tuple([
                    text("profile_id"),
                    text("principal_id"),
                    text("request_id"),
                    text("session_id"),
                    text("route"),
                ]),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.authority.bindings:_require_text",
            Args::new([this.clone(), Val::tuple([text("legacy_session_id")])])
                .with("optional", Val::Bool(true)),
        )
        .await?;
        if (!world.get(&this, "created_source").await?.is_none())
            && !(world
                .is_instance(
                    &world.get(&this, "created_source").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "NewSessionBinding.created_source must be a string or None",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let source = world
            .call(
                &world.get(&this, "policy").await?,
                "get",
                Args::new([text("source")]),
            )
            .await?;
        if !(world
            .is_instance(&source, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&source).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "NewSessionBinding.policy['source'] must be a non-empty string",
                    )]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_instance(
                &world
                    .call(
                        &world.get(&this, "policy").await?,
                        "get",
                        Args::new([text("request_json")]),
                    )
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("NewSessionBinding.policy['request_json'] must be a string (the replay dedup digest)")])).await?).await);
        }
        let mut each_1 = Each::of(world, &Val::tuple([text("model"), text("cwd")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if !contains(world, &world.get(&this, "policy").await?, &name).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("NewSessionBinding.policy must carry ");
                            shown_3 += &shown(world, &name, 'r', "").await?;
                            shown_3.push_str(" (a string or None)");
                            Val::from(shown_3)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
            let value = world
                .call(
                    &world.get(&this, "policy").await?,
                    "get",
                    Args::new([name.clone()]),
                )
                .await?;
            if !value.is_none()
                && !(world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("NewSessionBinding.policy[");
                            shown_4 += &shown(world, &name, 'r', "").await?;
                            shown_4.push_str("] must be a string or None");
                            Val::from(shown_4)
                        }]),
                    )
                    .await?,
                )
                .await);
            }
        }
        if !equal(
            world,
            &world
                .call(
                    &world.get(&this, "entry").await?,
                    "get",
                    Args::new([text("session_id")]),
                )
                .await?,
            &world.get(&this, "session_id").await?,
        )
        .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("NewSessionBinding.entry['session_id'] must equal session_id: a reservation targets its own transcript")])).await?).await);
        }
        call(
            world,
            "persistence.authority.bindings:_require_iso",
            Args::new([
                world
                    .call(
                        &world.get(&this, "entry").await?,
                        "get",
                        Args::new([text("created_at")]),
                    )
                    .await?,
                text("created_at"),
                text("NewSessionBinding"),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.authority.bindings:_require_iso",
            Args::new([
                world
                    .call(
                        &world.get(&this, "entry").await?,
                        "get",
                        Args::new([text("updated_at")]),
                    )
                    .await?,
                text("updated_at"),
                text("NewSessionBinding"),
            ]),
        )
        .await?;
        let origin = world
            .call(
                &world.get(&this, "entry").await?,
                "get",
                Args::new([text("origin")]),
            )
            .await?;
        if !(world
            .is_instance(
                &origin,
                &world
                    .look_up("persistence.authority.bindings:Mapping")
                    .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&origin, "get", Args::new([text("chat_id")]))
                        .await?,
                )
                .await?)
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("NewSessionBinding.entry['origin'] must be a mapping with a non-empty 'chat_id'")])).await?).await);
        }
        if (!world.get(&this, "lineage").await?.is_none())
            && !(world.is_true(&world.get(&this, "lineage").await?).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("NewSessionBinding.lineage must be non-empty when set")]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.bindings:SessionBinding.current_target`
fn session_binding_current_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.authority.bindings:SessionId",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world.get(&this, "entry").await?,
                        "get",
                        Args::new([text("session_id")]),
                    )
                    .await?]),
            )
            .await?]),
        )
        .await
    })
}

/// `persistence.authority.bindings:NewApiBinding.__post_init__`
fn new_api_binding_post_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "persistence.authority.bindings:_require_text",
            Args::new([
                this.clone(),
                Val::tuple([text("session_id"), text("route"), text("storage_source")]),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.authority.bindings:_require_text",
            Args::new([
                this.clone(),
                Val::tuple([text("title"), text("declared_key"), text("caller_key")]),
            ])
            .with("optional", Val::Bool(true)),
        )
        .await?;
        if !(world
            .is_instance(
                &world
                    .call(
                        &world.get(&this, "origin").await?,
                        "get",
                        Args::new([text("user_id")]),
                    )
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("NewApiBinding.origin['user_id'] must be a string")]),
                )
                .await?,
            )
            .await);
        }
        if !equal(
            world,
            &world
                .call(
                    &world.get(&this, "entry").await?,
                    "get",
                    Args::new([text("session_id")]),
                )
                .await?,
            &world.get(&this, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "NewApiBinding.entry['session_id'] must equal session_id",
                    )]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "persistence.authority.bindings:_require_iso",
            Args::new([
                world
                    .call(
                        &world.get(&this, "entry").await?,
                        "get",
                        Args::new([text("created_at")]),
                    )
                    .await?,
                text("created_at"),
                text("NewApiBinding"),
            ]),
        )
        .await?;
        call(
            world,
            "persistence.authority.bindings:_require_iso",
            Args::new([
                world
                    .call(
                        &world.get(&this, "entry").await?,
                        "get",
                        Args::new([text("updated_at")]),
                    )
                    .await?,
                text("updated_at"),
                text("NewApiBinding"),
            ]),
        )
        .await?;
        if !equal(
            world,
            &world
                .call(
                    &world.get(&this, "receipt").await?,
                    "get",
                    Args::new([text("session_id")]),
                )
                .await?,
            &world.get(&this, "session_id").await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "NewApiBinding.receipt['session_id'] must equal session_id",
                    )]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `persistence.authority.bindings:SessionBindingRepository.reserve`
fn session_binding_repository_reserve(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.adopt_untracked_compression`
fn session_binding_repository_adopt_untracked_compression(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.reset_target`
fn session_binding_repository_reset_target(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.end_idle`
fn session_binding_repository_end_idle(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.bind_api`
fn session_binding_repository_bind_api(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.release_handed_off_receipts`
fn session_binding_repository_release_handed_off_receipts(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.target_has_history`
fn session_binding_repository_target_has_history(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.receipt`
fn session_binding_repository_receipt(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.local_session_ids`
fn session_binding_repository_local_session_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.acp_session_ids`
fn session_binding_repository_acp_session_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.list_lineages`
fn session_binding_repository_list_lineages(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.binding_marks`
fn session_binding_repository_binding_marks(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.lineage_owner`
fn session_binding_repository_lineage_owner(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.conversation_ids`
fn session_binding_repository_conversation_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.validate_lineage`
fn session_binding_repository_validate_lineage(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.compression_adoptable`
fn session_binding_repository_compression_adoptable(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.restorable`
fn session_binding_repository_restorable(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.authorize_history`
fn session_binding_repository_authorize_history(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.api_binding`
fn session_binding_repository_api_binding(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.declared_session`
fn session_binding_repository_declared_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.legacy_adoption_scan`
fn session_binding_repository_legacy_adoption_scan(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.history_binding`
fn session_binding_repository_history_binding(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.history_bindings`
fn session_binding_repository_history_bindings(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.handoff_head`
fn session_binding_repository_handoff_head(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.bindings:SessionBindingRepository.boot_session_ids`
fn session_binding_repository_boot_session_ids(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.authority.bindings:local_session_id",
        local_session_id
    ),
    code!(
        "persistence.authority.bindings:cron_request_id",
        cron_request_id
    ),
    code!(
        "persistence.authority.bindings:cron_run_from_request",
        cron_run_from_request
    ),
    code!(
        "persistence.authority.bindings:legacy_cron_run_job",
        legacy_cron_run_job
    ),
    code!(
        "persistence.authority.bindings:api_generation_id",
        api_generation_id
    ),
    code!(
        "persistence.authority.bindings:room_session_id",
        room_session_id
    ),
    code!(
        "persistence.authority.bindings:generation_request_id",
        generation_request_id
    ),
    code!("persistence.authority.bindings:_require_iso", require_iso),
    code!("persistence.authority.bindings:_require_text", require_text),
    code!(
        "persistence.authority.bindings:NewSessionBinding.__post_init__",
        new_session_binding_post_init
    ),
    code!(
        "persistence.authority.bindings:SessionBinding.current_target",
        session_binding_current_target
    ),
    code!(
        "persistence.authority.bindings:NewApiBinding.__post_init__",
        new_api_binding_post_init
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.reserve",
        session_binding_repository_reserve
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.adopt_untracked_compression",
        session_binding_repository_adopt_untracked_compression
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.reset_target",
        session_binding_repository_reset_target
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.end_idle",
        session_binding_repository_end_idle
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.bind_api",
        session_binding_repository_bind_api
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.release_handed_off_receipts",
        session_binding_repository_release_handed_off_receipts
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.target_has_history",
        session_binding_repository_target_has_history
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.receipt",
        session_binding_repository_receipt
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.local_session_ids",
        session_binding_repository_local_session_ids
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.acp_session_ids",
        session_binding_repository_acp_session_ids
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.list_lineages",
        session_binding_repository_list_lineages
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.binding_marks",
        session_binding_repository_binding_marks
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.lineage_owner",
        session_binding_repository_lineage_owner
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.conversation_ids",
        session_binding_repository_conversation_ids
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.validate_lineage",
        session_binding_repository_validate_lineage
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.compression_adoptable",
        session_binding_repository_compression_adoptable
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.restorable",
        session_binding_repository_restorable
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.authorize_history",
        session_binding_repository_authorize_history
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.api_binding",
        session_binding_repository_api_binding
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.declared_session",
        session_binding_repository_declared_session
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.legacy_adoption_scan",
        session_binding_repository_legacy_adoption_scan
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.history_binding",
        session_binding_repository_history_binding
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.history_bindings",
        session_binding_repository_history_bindings
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.handoff_head",
        session_binding_repository_handoff_head
    ),
    code!(
        "persistence.authority.bindings:SessionBindingRepository.boot_session_ids",
        session_binding_repository_boot_session_ids
    ),
];
