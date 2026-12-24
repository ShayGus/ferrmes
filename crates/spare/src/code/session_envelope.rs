//! `gateway.session_envelope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_envelope:_native_metadata`
fn native_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let metadata = world.get(&event, "metadata").await?;
        if !world.is_true(&metadata).await? {
            return Ok(NewDict::default().done());
        }
        if !(world
            .is_instance(&metadata, &world.name("builtins:dict")?)
            .await?)
            || (!equal(
                world,
                &world.get(&event, "source.platform.value").await?,
                &text("whatsapp"),
            )
            .await?)
            || !(ordered(
                world,
                &call(world, "builtins:set", Args::new([metadata.clone()])).await?,
                &world
                    .look_up("gateway.session_envelope:_WHATSAPP_METADATA")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&metadata, "get", Args::new([text("whatsapp_native_type")]))
                    .await?,
                world
                    .call(&metadata, "get", Args::new([text("whatsapp_native")]))
                    .await?,
            ]),
        )
        .await?;
        let kind = part_1;
        let native = part_2;
        if (!kind.is_none()
            && !(world
                .is_instance(&kind, &world.name("builtins:str")?)
                .await?
                && ('compare: {
                    let side_5 = Val::Int(0);
                    let side_3 = call(world, "builtins:len", Args::new([kind.clone()])).await?;
                    if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_lt).await?) {
                        break 'compare false;
                    }
                    let side_4 = Val::Int(64);
                    if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                        break 'compare false;
                    }
                    true
                })))
            || (!contains(
                world,
                &Val::tuple([Val::None, Val::Bool(true)]),
                &world
                    .call(&metadata, "get", Args::new([text("whatsapp_from_owner")]))
                    .await?,
            )
            .await?)
            || (!native.is_none()
                && !(world
                    .is_instance(&native, &world.name("builtins:dict")?)
                    .await?
                    && (ordered(
                        world,
                        &call(world, "builtins:set", Args::new([native.clone()])).await?,
                        &world
                            .look_up("gateway.session_envelope:_WHATSAPP_NATIVE_KEYS")
                            .await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?)))
        {
            return Ok(Val::None);
        }
        let projected = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &Val::tuple([text("whatsapp_native_type"), text("whatsapp_from_owner")]),
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let key = thing_8;
                if !(contains(world, &metadata, &key).await?) {
                    continue;
                }
                new_6.put(key.clone(), item(world, &metadata, &key).await?);
            }
            new_6.done()
        };
        if !native.is_none() {
            let mut encoded = Val::None;
            let mut done_9 = block(async {
                encoded = call(
                    world,
                    "json:dumps",
                    Args::new([native.clone()])
                        .with("ensure_ascii", Val::Bool(false))
                        .with("allow_nan", Val::Bool(false)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(
                    world,
                    &error_10,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_9 = block(async {
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.call(&encoded, "encode", Args::default()).await?]),
                )
                .await?,
                &world
                    .look_up("gateway.session_envelope:_WHATSAPP_NATIVE_MAX_BYTES")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                put_item(
                    world,
                    &projected,
                    &text("whatsapp_native"),
                    call(world, "json:loads", Args::new([encoded.clone()])).await?,
                )
                .await?;
            }
        }
        Ok(projected.clone())
    })
}

/// `gateway.session_envelope:_adapter_event`
fn adapter_event(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let changes = locals.take("changes");
        world
            .call(
                &changes,
                "update",
                Args::new([{
                    let new_1 = NewDict::default();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .look_up("gateway.session_envelope:_MEDIA_FIELDS")
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        if !(call(
                            world,
                            "builtins:getattr",
                            Args::new([event.clone(), name.clone()]),
                        )
                        .await?
                        .is_none())
                        {
                            continue;
                        }
                        new_1.put(name.clone(), list(vec![]));
                    }
                    new_1.done()
                }]),
            )
            .await?;
        call(
            world,
            "gateway.session_envelope:_drop_remote_media",
            Args::new([if world.is_true(&changes).await? {
                call(
                    world,
                    "gateway.session_envelope:replace",
                    Args::new([event.clone()])
                        .all_named(&changes, world)
                        .await?,
                )
                .await?
            } else {
                event.clone()
            }]),
        )
        .await
    })
}

/// `gateway.session_envelope:_event_clause`
fn event_clause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        let provenance = locals.take("provenance");
        let fresh_roles = locals.take("fresh_roles");
        let source = world.get(&event, "source").await?;
        if source.is_none() {
            return Ok(text("source"));
        }
        if !(world
            .is_instance(
                &world.get(&event, "text").await?,
                &world.name("builtins:str")?,
            )
            .await?)
        {
            return Ok(text("text"));
        }
        if !(world
            .is_instance(
                &world.get(&event, "message_type").await?,
                &world
                    .look_up("gateway.session_envelope:MessageType")
                    .await?,
            )
            .await?)
        {
            return Ok(text("message_type"));
        }
        if world
            .is_true(&world.call(&event, "get_command", Args::default()).await?)
            .await?
        {
            return Ok(text("command"));
        }
        if world.is_true(&world.get(&event, "internal").await?).await? {
            return Ok(text("internal"));
        }
        if call(
            world,
            "gateway.session_envelope:_native_metadata",
            Args::new([event.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(text("metadata"));
        }
        if world
            .is_true(&world.get(&event, "prompt_response").await?)
            .await?
        {
            return Ok(text("prompt_response"));
        }
        if world
            .is_true(&world.get(&source, "role_authorized").await?)
            .await?
            && !world.is_true(&fresh_roles).await?
        {
            return Ok(text("role_authorized_without_fresh_roles"));
        }
        if world
            .is_true(&world.get(&source, "delivered_via_upstream_relay").await?)
            .await?
            && !(world.is_true(&provenance).await?
                && (contains(world, &provenance, &text("relay")).await?))
        {
            return Ok(text("upstream_relay_without_provenance"));
        }
        if world
            .is_true(&world.get(&source, "profile_route_rejected").await?)
            .await?
        {
            return Ok(text("profile_route_rejected"));
        }
        if (!call(
            world,
            "builtins:getattr",
            Args::new([
                source.clone(),
                text("_authorization_profile_home"),
                Val::None,
            ]),
        )
        .await?
        .is_none())
            && provenance.is_none()
        {
            return Ok(text("authorization_home_without_provenance"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world.get(&runner, "config").await?,
                        text("multiplex_profiles"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
            && provenance.is_none()
        {
            return Ok(text("multiplex_without_provenance"));
        }
        Ok(Val::None)
    })
}

/// `gateway.session_envelope:_validate_native`
fn validate_native(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let event = locals.take("event");
        let provenance = locals.take("provenance");
        let fresh_roles = locals.take("fresh_roles");
        let source = world.get(&event, "source").await?;
        let mut clause = Val::None;
        if !{
            clause = call(
                world,
                "gateway.session_envelope:_event_clause",
                Args::new([
                    runner.clone(),
                    event.clone(),
                    provenance.clone(),
                    fresh_roles.clone(),
                ]),
            )
            .await?;
            clause.clone()
        }
        .is_none()
        {
            call(
                world,
                "gateway.session_envelope:_refuse",
                Args::new([event.clone(), text("invalid_params"), clause.clone()]),
            )
            .await?;
        }
        let mut restore_provenance = Val::None;
        if !provenance.is_none() {
            restore_provenance = world
                .look_up("gateway.session_ingress_context:restore_provenance")
                .await?;
            world
                .call(
                    &restore_provenance,
                    "__call__",
                    Args::new([runner.clone(), source.clone(), provenance.clone()]),
                )
                .await?;
        }
        let mut delegated = {
            let first_2 = fresh_roles.clone();
            if world.is_true(&first_2).await? {
                first_2
            } else {
                call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_1 = provenance.clone();
                        if world.is_true(&first_1).await? {
                            Val::Bool(contains(world, &provenance, &text("relay")).await?)
                        } else {
                            first_1
                        }
                    }]),
                )
                .await?
            }
        };
        if !world.is_true(&delegated).await? {
            delegated = world
                .call(
                    &runner,
                    "_adapter_flag",
                    Args::new([
                        world.get(&source, "platform").await?,
                        text("authorization_is_upstream"),
                        world
                            .call(
                                &runner,
                                "_adapter_profile_for_source",
                                Args::new([source.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &runner,
                        "_is_user_authorized_for_source",
                        Args::new([source.clone()])
                            .with("allow_adapter_delegation", delegated.clone()),
                    )
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "gateway.session_envelope:_refuse",
                Args::new([
                    event.clone(),
                    text("permission_denied"),
                    text("user_not_authorized"),
                ]),
            )
            .await?;
        }
        let mut name = Val::None;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                text("channel_prompt"),
                text("channel_context"),
                text("reply_anchor_override"),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            name = thing_4;
            if (!call(
                world,
                "builtins:getattr",
                Args::new([event.clone(), name.clone()]),
            )
            .await?
            .is_none())
                && !(world
                    .is_instance(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([event.clone(), name.clone()]),
                        )
                        .await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
            {
                call(
                    world,
                    "gateway.session_envelope:_refuse",
                    Args::new([event.clone(), text("invalid_params"), name.clone()]),
                )
                .await?;
            }
        }
        if (!world.get(&event, "reply_expected").await?.is_none())
            && (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&event, "reply_expected").await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ))
        {
            call(
                world,
                "gateway.session_envelope:_refuse",
                Args::new([
                    event.clone(),
                    text("invalid_params"),
                    text("reply_expected"),
                ]),
            )
            .await?;
        }
        let mut each_5 = Each::of(
            world,
            &world
                .look_up("gateway.session_envelope:_VOICE_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            name = thing_6;
            if !is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([event.clone(), name.clone()]),
                    )
                    .await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ) {
                call(
                    world,
                    "gateway.session_envelope:_refuse",
                    Args::new([event.clone(), text("invalid_params"), name.clone()]),
                )
                .await?;
            }
        }
        let skill = world.get(&event, "auto_skill").await?;
        if !(skill.is_none()
            || world
                .is_instance(&skill, &world.name("builtins:str")?)
                .await?
            || (world
                .is_instance(&skill, &world.name("builtins:list")?)
                .await?
                && {
                    let mut found_7 = true;
                    let mut each_9 = Each::of(world, &skill).await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let item_ = thing_10;
                        if !(world
                            .is_instance(&item_, &world.name("builtins:str")?)
                            .await?)
                        {
                            found_7 = false;
                            break 'search_8;
                        }
                    }
                    found_7
                }))
        {
            call(
                world,
                "gateway.session_envelope:_refuse",
                Args::new([event.clone(), text("invalid_params"), text("auto_skill")]),
            )
            .await?;
        }
        if !{
            clause = call(
                world,
                "gateway.session_envelope:_media_clause",
                Args::new([event.clone()]),
            )
            .await?;
            clause.clone()
        }
        .is_none()
        {
            call(
                world,
                "gateway.session_envelope:_refuse",
                Args::new([event.clone(), text("invalid_params"), clause.clone()]),
            )
            .await?;
        }
        let encoded_source = world.call(&source, "to_dict", Args::default()).await?;
        put_item(
            world,
            &encoded_source,
            &text("is_bot"),
            world.get(&source, "is_bot").await?,
        )
        .await?;
        let restored_source = world
            .call(
                &world
                    .look_up("gateway.session_envelope:SessionSource")
                    .await?,
                "from_dict",
                Args::new([encoded_source.clone()]),
            )
            .await?;
        world
            .set(
                &restored_source,
                "is_bot",
                world.get(&source, "is_bot").await?,
            )
            .await?;
        if !provenance.is_none() {
            world
                .call(
                    &restore_provenance,
                    "__call__",
                    Args::new([runner.clone(), restored_source.clone(), provenance.clone()]),
                )
                .await?;
        }
        let adapter = world
            .call(&runner, "_adapter_for_source", Args::new([source.clone()]))
            .await?;
        if adapter.is_none()
            || (!is_same(
                &world
                    .call(
                        &runner,
                        "_adapter_for_source",
                        Args::new([restored_source.clone()]),
                    )
                    .await?,
                &adapter,
            ))
        {
            call(
                world,
                "gateway.session_envelope:_refuse",
                Args::new([
                    event.clone(),
                    text("not_found"),
                    if adapter.is_none() {
                        text("adapter")
                    } else {
                        text("adapter_mismatch")
                    },
                ]),
            )
            .await?;
        }
        Ok(encoded_source.clone())
    })
}

/// `gateway.session_envelope:restore_native_source`
fn restore_native_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let mut runner = locals.take("runner");
        let envelope = item(world, &payload, &text("native_text_v1")).await?;
        let source = world
            .call(
                &world
                    .look_up("gateway.session_envelope:SessionSource")
                    .await?,
                "from_dict",
                Args::new([item(world, &envelope, &text("source")).await?]),
            )
            .await?;
        world
            .set(
                &source,
                "is_bot",
                item(
                    world,
                    &item(world, &envelope, &text("source")).await?,
                    &text("is_bot"),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &source,
                "role_authorized",
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&envelope, "get", Args::new([text("reauthorize")]))
                            .await?,
                        &text("roles"),
                    )
                    .await?,
                ),
            )
            .await?;
        if contains(world, &envelope, &text("provenance")).await? {
            let callback_runner = world
                .look_up("gateway.session_ingress_context:callback_runner")
                .await?;
            let restore_provenance = world
                .look_up("gateway.session_ingress_context:restore_provenance")
                .await?;
            runner = {
                let first_1 = runner.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .call(&callback_runner, "__call__", Args::default())
                        .await?
                }
            };
            if !runner.is_none() {
                world
                    .call(
                        &restore_provenance,
                        "__call__",
                        Args::new([
                            runner.clone(),
                            source.clone(),
                            item(world, &envelope, &text("provenance")).await?,
                        ]),
                    )
                    .await?;
            }
        }
        Ok(source.clone())
    })
}

/// `gateway.session_envelope:check_native_route`
fn check_native_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let payload = locals.take("payload");
        let session_id = locals.take("session_id");
        let available_source = locals.take("available_source");
        let adapter = locals.take("adapter");
        if contains(
            world,
            &item(world, &payload, &text("native_text_v1")).await?,
            &text("automation"),
        )
        .await?
        {
            let check_automation_route = world
                .look_up("gateway.session_automation:check_automation_route")
                .await?;
            return world
                .call(
                    &check_automation_route,
                    "__call__",
                    Args::new([
                        runner.clone(),
                        payload.clone(),
                        session_id.clone(),
                        available_source.clone(),
                        adapter.clone(),
                    ]),
                )
                .await;
        }
        let event = call(
            world,
            "gateway.session_envelope:restore_native",
            Args::new([payload.clone(), runner.clone()]),
        )
        .await?;
        let provenance = world
            .call(
                &item(world, &payload, &text("native_text_v1")).await?,
                "get",
                Args::new([text("provenance")]),
            )
            .await?;
        let scope_1 = call(
            world,
            "gateway.session_envelope:_role_checked_scopes",
            Args::new([
                runner.clone(),
                world.get(&event, "source").await?,
                provenance.clone(),
            ]),
        )
        .await?;
        let entered_3 = enter_async(world, &scope_1).await?;
        let done_2 = block(async {
            let fresh_roles = entered_3;
            call(
                world,
                "gateway.session_envelope:_validate_native",
                Args::new([
                    runner.clone(),
                    event.clone(),
                    provenance.clone(),
                    fresh_roles.clone(),
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave_async(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let route = item(
            world,
            &item(world, &payload, &text("native_text_v1")).await?,
            &text("route"),
        )
        .await?;
        let store = world.get(&runner, "session_store").await?;
        if (!equal(
            world,
            &world
                .call(
                    &store,
                    "_generate_session_key",
                    Args::new([world.get(&event, "source").await?]),
                )
                .await?,
            &route,
        )
        .await?)
            || (!equal(
                world,
                &world
                    .call(
                        &store,
                        "_generate_session_key",
                        Args::new([available_source.clone()]),
                    )
                    .await?,
                &route,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_envelope:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let entry = world
            .call(&store, "lookup_by_session_key", Args::new([route.clone()]))
            .await?;
        if entry.is_none()
            || (!equal(world, &world.get(&entry, "session_id").await?, &session_id).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_envelope:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        if adapter.is_none()
            || (!is_same(
                &world
                    .call(
                        &runner,
                        "_adapter_for_source",
                        Args::new([world.get(&event, "source").await?]),
                    )
                    .await?,
                &adapter,
            ))
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_envelope:AuthorityRefusal",
                    Args::new([text("not_found")]),
                )
                .await?,
            )
            .await);
        }
        if equal(
            world,
            &world.get(&event, "source.platform.value").await?,
            &text("webhook"),
        )
        .await?
        {
            let route_digest = world
                .look_up("gateway.platforms.webhook_delivery:route_digest")
                .await?;
            let validate_destination = world
                .look_up("gateway.platforms.webhook_delivery:validate_destination")
                .await?;
            let envelope = item(world, &payload, &text("native_text_v1")).await?;
            world
                .call(
                    &validate_destination,
                    "__call__",
                    Args::new([world
                        .call(&envelope, "get", Args::new([text("webhook_delivery")]))
                        .await?]),
                )
                .await?;
            if !equal(
                world,
                &world
                    .call(&envelope, "get", Args::new([text("webhook_route")]))
                    .await?,
                &world
                    .call(
                        &route_digest,
                        "__call__",
                        Args::new([adapter.clone(), world.get(&event, "source.chat_id").await?]),
                    )
                    .await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_envelope:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        Ok(Val::tuple([
            world.get(&event, "source").await?,
            route.clone(),
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_envelope:_native_metadata", native_metadata),
    code!("gateway.session_envelope:_adapter_event", adapter_event),
    code!("gateway.session_envelope:_event_clause", event_clause),
    code!("gateway.session_envelope:_validate_native", validate_native),
    code!(
        "gateway.session_envelope:restore_native_source",
        restore_native_source
    ),
    code!(
        "gateway.session_envelope:check_native_route",
        check_native_route
    ),
];
